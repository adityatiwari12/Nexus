# Milestone 5 measurements

Measured on 2026-12-26 with release builds, as a standard user, on the machine described in [milestone-1.md](milestone-1.md). These are results from one machine, not guarantees.

The fixture has 10,007 generated documents: 3,000 DOCX, 2,000 PDF with one page each, and 5,000 text files, with 360 to 720 invented words each. Real documents are often larger and slower to read.

## Reading

`cargo run --release -p nexus-content --example measure_content <folder> <words>`, two runs with a warm cache:

| | Result |
|---|---|
| Reading 10,007 documents into an empty index | 3.5 and 3.6 s |
| Size of the text index in the application | 46 MB |

## Searching

60 runs each, names and text together. The higher p95 of two runs:

| Matches | p95 | Target |
|---|---|---|
| 4 | 0.6 ms | ≤ 200 ms |
| 236 | 0.9 ms | |
| 2,230 | 3.1 ms | |
| 4,843 | 6.3 ms | |
| Two words, 1,098 | 2.1 ms | |

In the application, from text to painted results, 48 searches: p50 13 ms, p95 21 ms.

A new text file was found by its text after 1.5 s, and a deleted one was gone after 1.0 s (one or two runs).

## Not measured

Large real document collections, documents close to the limits, a cold cache, reading on battery power, and memory while reading.
