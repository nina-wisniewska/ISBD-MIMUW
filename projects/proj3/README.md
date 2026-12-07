# Projekt 3 – wczytywanie danych z pliku CSV

Prosty system bazodanowy napisany w Rust, wykorzystujący reprezentację kolumnową i format plików z projektu 2. Interfejs REST umożliwia tworzenie i usuwanie tabel, import danych z CSV oraz odczyt danych z tabeli. Obsługiwane typy kolumn to `INT64` i `VARCHAR`.

## Budowa projektu

- `batch`, `encoding`, `format`, `metrics` – moduły z projektu 2.
- `models` – struktury odpowiadające typom i polom interfejsu OpenAPI.
- `metastore` – przechowywanie schematów tabel i list plików.
- `planner` – sprawdzenie zapytania i przygotowanie planu.
- `executor` – wykonanie planu (import CSV lub odczyt plików).
- `api` – serwer REST oraz rejestr zapytań.

Metastore jest zapisywany w `storage/metastore.json`. Dane każdej tabeli znajdują się w osobnym katalogu `storage/tables/<tableId>`. Operacja COPY zapisuje nowy plik z partiami po maksymalnie 1024 wiersze. Plik zostaje dodany do metastore dopiero po zakończeniu importu. W razie błędu niekompletny plik jest usuwany, a dotychczasowe dane pozostają bez zmian. Metastore jest zapisywany przez podmianę pliku tymczasowego.

Zapytania są wykonywane asynchronicznie. Jedna blokada chroni operacje na tabelach i ich plikach, dzięki czemu trwający SELECT nie utraci dostępu do plików, a nieukończony COPY nie jest widoczny dla innych zapytań. Zapytania oczekujące na blokadę mają status `CREATED`. Rejestr zapytań ma osobną blokadę. Wyniki SELECT są przechowywane w pamięci do ich zwolnienia lub restartu aplikacji.

W pliku `openapi.yaml` znajduje się kopia specyfikacji interfejsu z repozytorium przedmiotu. Projekt realizuje podstawowy SELECT z projektu 3 (`tableName`), a także proste odwołania do kolumn (`columnClauses`) z aktualnej specyfikacji. Nie obsługuje wyrażeń, filtrowania ani sortowania z projektu 4.

## Kompilacja i uruchomienie

Wymagany jest Rust z Cargo oraz `make`.

```bash
make
make test
cargo run --release
```

Serwer domyślnie działa na porcie 8080. Konfigurację można zmienić przez zmienne środowiskowe `PORT`, `STORAGE_DIR` i `DB_AUTHOR`. Nazwa autora domyślnie pochodzi z pola `authors` w `Cargo.toml`.

```bash
PORT=8081 STORAGE_DIR=./storage cargo run --release
```

## Docker

Należy zainstalować Docker Desktop (macOS, Windows) lub Docker Engine (Linux) i uruchomić usługę Dockera. Następnie w katalogu `proj3`:

```bash
docker info
make docker
```

Powstanie obraz `isbd-mimuw-db:latest`. Do uruchomienia bazy z przykładowym plikiem CSV można użyć:

```bash
docker volume create proj3-data
docker run -d --name proj3-db -p 127.0.0.1:8080:8080 \
  -v "$PWD/examples:/data:ro" \
  -v proj3-data:/storage \
  isbd-mimuw-db:latest
```

Katalog `/data` zawiera pliki CSV dostępne dla serwera. Wolumen `proj3-data` przechowuje metadane i pliki tabel niezależnie od kontenera. Sprawdzenie działania:

```bash
docker logs proj3-db
curl http://localhost:8080/system/info
curl http://localhost:8080/tables
```

Zatrzymanie i ponowne uruchomienie:

```bash
docker stop proj3-db
docker start proj3-db
```

Usunięcie kontenera nie usuwa nazwanego wolumenu:

```bash
docker stop proj3-db
docker rm proj3-db
```

Aplikacja jest przeznaczona do uruchamiania lokalnie. Operacja COPY odczytuje ścieżki z punktu widzenia serwera; interfejs nie wymaga uwierzytelniania.

## Przykład użycia REST API

Poniższe polecenia zakładają uruchomienie kontenera z katalogiem `examples` zamontowanym jako `/data`. Przy uruchomieniu bez Dockera należy zamiast `/data/people.csv` podać `examples/people.csv`.

Tworzenie tabeli:

```bash
curl -X PUT http://localhost:8080/table \
  -H 'Content-Type: application/json' \
  -d '{"name":"people","columns":[{"name":"id","type":"INT64"},{"name":"name","type":"VARCHAR"}]}'
```

Odpowiedzią jest identyfikator tabeli w postaci napisu JSON.

Import CSV:

```bash
curl -X POST http://localhost:8080/query \
  -H 'Content-Type: application/json' \
  -d '{"queryDefinition":{"sourceFilepath":"/data/people.csv","destinationTableName":"people","doesCsvContainHeader":true}}'
```

Odpowiedzią jest identyfikator zapytania. Należy sprawdzić jego status (zastępując `QUERY_ID` otrzymanym identyfikatorem, bez cudzysłowów):

```bash
curl http://localhost:8080/query/QUERY_ID
```

Po uzyskaniu statusu `COMPLETED` można wykonać SELECT:

```bash
curl -X POST http://localhost:8080/query \
  -H 'Content-Type: application/json' \
  -d '{"queryDefinition":{"tableName":"people"}}'
```

Sprawdzenie statusu nowego zapytania i pobranie wyniku:

```bash
curl http://localhost:8080/query/SELECT_ID
curl http://localhost:8080/result/SELECT_ID
```

Wynik ma postać tablicy partii danych:

```json
[{"rowCount":3,"columns":[[1,2,3],["Anna","Jan","Karolina"]]}]
```

Opcjonalnie można ograniczyć liczbę wierszy i zwolnić wynik po odczycie:

```bash
curl -X GET http://localhost:8080/result/SELECT_ID \
  -H 'Content-Type: application/json' \
  -d '{"rowLimit":2,"flushResult":true}'
```

W przypadku statusu `FAILED` szczegóły błędu są dostępne pod `/error/QUERY_ID`.

Usunięcie tabeli:

```bash
curl -X DELETE http://localhost:8080/table/TABLE_ID
```

### Mapowanie kolumn

Bez `destinationColumns` kolejność kolumn w CSV musi odpowiadać kolejności kolumn w schemacie tabeli. Mapowanie jest listą nazw kolumn docelowych w kolejności występowania w CSV. Przykładowo dla CSV `name,id` oraz tabeli `id,name` należy przekazać `"destinationColumns":["name","id"]`.

Dodatkową kolumnę CSV można pominąć przez pusty napis w odpowiedniej pozycji, np. `"destinationColumns":["name","","id"]`. Jeśli mapowanie kończy się przed ostatnią kolumną CSV, pozostałe kolumny są pomijane. Każda kolumna tabeli musi zostać wskazana dokładnie raz. Nagłówek, jeśli występuje, jest pomijany podczas importu.

## Testy

`make test` uruchamia zachowane testy warstwy fizycznej z projektu 2 oraz testy metastore, mapowania kolumn, importu wielu partii i wycofania błędnego COPY.

Testy publicznego interfejsu (PIT) znajdują się w katalogu `pit` głównego repozytorium. Wymagają Go (wersja podana w `pit/go.mod`) i działającego Dockera. Po zbudowaniu obrazu w katalogu `proj3` należy przejść do `pit`:

```bash
make docker
cd ../../pit
go test ./tests -v -count=1 -interface-version=1 -db-run-docker=true
```

Testy automatycznie uruchamiają własny kontener oraz montują testowe pliki CSV. Wersja interfejsu `1` wybiera testy projektu 3. Testy projektu 4 oraz testy obciążeniowe bez podanego limitu pamięci są pomijane.

Tryb asynchroniczny i dodatkowe testy obciążeniowe:

```bash
go test ./tests -v -count=1 -interface-version=1 -db-run-docker=true -async
go test ./tests -v -count=1 -interface-version=1 -db-run-docker=true -run TestV1_Stress -db-memory=268435456
```

Trwałość danych można też sprawdzić ręcznie: utworzyć tabelę i zaimportować CSV, zatrzymać i ponownie uruchomić kontener, a następnie ponownie wykonać SELECT. Identyfikatory zapytań nie są zachowywane pomiędzy uruchomieniami.
