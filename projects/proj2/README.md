# ISBD - Projekt 2

Kolumnowy format pliku binarnego z odczytem danych partiami i obliczaniem podstawowych statystyk

## Struktura projektu

- `src/batch.rs` - reprezentacja kolumnowa danych i dostęp do wartości (`get`/`set`)
- `src/encoding.rs` - kodowanie liczb, wartości boolean i napisów
- `src/format.rs` - zapis i odczyt plików
- `src/metrics.rs` - obliczanie statystyk dla kolejnych batchy
- `src/main.rs` - program uruchamiany z wiersza poleceń
- `examples/sample.db` - przykładowy plik (INT64, BOOLEAN, 2 x VARCHAR)

## Format pliku

Wszystkie wielobajtowe liczby są zapisywane w porządku little-endian. Wersja formatu: 1.

| Pole | Rozmiar | Opis |
| --- | --- | --- |
| Magic | 4 bajty | `ISDB` |
| Wersja | 1 bajt | `1` |
| Liczba kolumn | u32 | Liczba kolumn w tabeli |
| Schemat każdej kolumny | u16 + bajty + u8 | Długość nazwy, nazwa UTF-8, typ (`1`=INT64, `2`=BOOLEAN, `3`=VARCHAR) |
| Liczba wierszy batcha | u32 | 1-1024; `0` oznacza koniec pliku |
| Blok każdej kolumny | u32 + bajty | Długość zakodowanego bloku i jego zawartość |

W każdym batchu kolumny są zapisane w kolejności określonej w schemacie i mają taką samą liczbę wierszy.

- **INT64:** różnice między kolejnymi wartościami (od początkowej wartości 0), arytmetyka 64-bitowa z zawijaniem, ZigZag i LEB128. Kodowanie rozpoczyna się od nowa dla każdego batcha.
- **BOOLEAN:** jedna wartość na bit, od najmłodszego bitu. Nieużywane bity ostatniego bajtu są zerowe.
- **VARCHAR:** pary `(długość u32, bajty UTF-8)` kompresowane algorytmem LZ4. Na początku bloku zapisany jest 4-bajtowy rozmiar danych przed kompresją (`lz4_flex::block::compress_prepend_size`).

## Kompilacja i uruchamianie

Wymagany jest Linux oraz Rust/Cargo. W katalogu projektu:

```sh
make all
./target/release/proj2 analyze examples/sample.db
./target/release/proj2 generate examples/another.db
```

Polecenie `generate` tworzy przykładowy plik, a `analyze` wypisuje średnią dla każdej kolumny INT64, entropię binarną dla BOOLEAN oraz łączną liczbę znaków ASCII dla VARCHAR. Dane są przetwarzane po jednym batchu.

## Testy

Projekt zawiera testy jednostkowe sprawdzające kodowanie danych, operacje na batchach i obliczanie metryk oraz test end-to-end weryfikujący poprawność serializacji i deserializacji poprzez porównanie danych wejściowych z odtworzonymi.

Uruchomienie testów:

```sh
make test
```