# TP2.0 vector fixture attribution and licenses

The two `can_messages.csv` files in this directory are copied verbatim from
the local read-only reference checkout:

- `data/test_tools/elm_kline_doip/KWP2000-CAN/tests/can/tp20/01_normal_flow/can_messages.csv`
  (SHA-256 `388d7a19374094f35b51a68d05ec9e2ab003059197c602440d3ac2e13781da43`)
- `data/test_tools/elm_kline_doip/KWP2000-CAN/tests/can/tp20/02_disconnecttest/can_messages.csv`
  (SHA-256 `49f2a3fee32a88d73acf5fa22490e815d84ac8fc3390f595738d70b8a28e4dba`)

Source project: **KWP2000-CAN**, Copyright (c) 2025 Elias, MIT License
(`data/test_tools/elm_kline_doip/KWP2000-CAN/LICENSE`).

The Rust implementation in `crates/openlaunch-core/src/tp20.rs` also
cross-checks protocol semantics against **pq-flasher** `tp20.py`
(`data/test_tools/elm_kline_doip/pq-flasher/tp20.py`), Copyright (c) 2021
Willem Melching, MIT License (`data/test_tools/elm_kline_doip/pq-flasher/LICENSE`).
No code was copied from either Python project.

## MIT License (both sources)

MIT License

Copyright (c) 2025 Elias (KWP2000-CAN)
Copyright (c) 2021 Willem Melching (pq-flasher)

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
