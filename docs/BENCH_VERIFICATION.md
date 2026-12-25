# WP16 Bench Doğrulama Runbook'u — Renault Clio IV X98 / EMS3140

> **DURUM: BLOCKED — bu ortamda bench donanımı, OBD adaptörü veya çalışma tezgâhı ECU'su yoktur; gerçek bench koşusu YAPILMAMIŞTIR.**
>
> Bu belge ve `tools/bench_check.py` yalnızca (a) gelecekteki gerçek bench
> yakalamasını doğrulamak ve sanitize etmek, (b) donanımsız sentetik
> self-test çalıştırmak içindir. Sentetik self-test PASS'ı bench kanıtı
> değildir. Tüm kayıtlar `vehicle_verified: false` kalır; bench yakalamaları
> ayrıca `bench_only: true`'dur ve **asla araç doğrulaması sayılmaz**.
> Gerçek bench koşusu fiziksel donanım bağlanıp yakalama alınana kadar
> **BLOCKED**'dır; `tools/bench_check.py status` her zaman `blocked` / exit 2
> döner, asla PASS döndürmez.
>
> **Kapsam:** WP16 madde 9 (donanım bench doğrulaması) ve paralel yürüyen
> WP16 madde 8 model dilimi (Renault Clio IV X98 EMS3140). Amaç, gerçek
> yakalamayı `SafetyMode::RealReadOnly` altında almak, ham logu git dışında
> tutmak ve sanitize edilmiş bench fixture'ı + `vehicle_verified:false`
> manifestini üretmektir. Bu belge hiçbir bench PASS'ı iddia etmez.

## 1. Hedef Profil ve Veri Dosyası

| Alan | Değer |
| :--- | :--- |
| Profil | `renault-clio-iv-x98-ems3140` |
| Araç / ECU | Renault Clio IV (`X98`) / Continental EMS3140 (`0C00_600_570_340_V1.4`) |
| ECU JSON (local, gitignored `data/`) | `data/ddt4all/ecu-json/EMS3140_0C00_600_570_340_V1.4_20210319T173721.json` |
| CAN istek / yanıt ID | `0x7E0` / `0x7E8` (11-bit, klasik CAN 500 kbit/s) |
| Okuma DID'leri | `0xF190` VIN, `0xF187` parça numarası (10 ASCII byte), `0x2001` soğutma suyu sıcaklığı, `0x2002` motor devri, `0x2003` araç hızı, `0x2005` batarya gerilimi |
| DTC okuma | `ReadDTCInformation.ReportDTC` (`0x19 0x02`, dosya şablonu `19 02 AF`, yanıt `59 02 ...`) |
| Negatif rutin testi | `Catalyst Routine Start` (`0x31 0x01 0x02 0x08` gönderilmemeli; CLI `Blocked` dönmeli) |

Not: `data/` bu repoda gitignored'dır; gerçek dosya yerel çalışma alanında
`data/ddt4all/ecu-json/` altında bulunur. Dosyanın kendi `obd.send_id=7E0` /
`obd.recv_id=7E8` değerleri profille uyumludur.

## 2. Donanım ve Kablolama Checklist'i (Fiziksel Bench — Henüz YOK)

- [ ] **Adaptör seçeneklerinden biri:**
  - **OBDLink EX** veya **vLinker FS** USB (Windows/Linux seri port; Linux
    `/dev/ttyUSB0`, Windows `COMx`). Kaliteli STN/ELM sınıfı adaptör kullanın;
    ucuz klon ELM327'ler uzun UDS yanıtlarını kesebilir.
  - **CANable 2.0** (Linux `SocketCAN`, `gs_usb`/candleLight sürücüsü):
    `can0` arayüzü. Bu profil klasik CAN 500 kbit/s'dir; **CAN-FD için `--fd`
    kullanmayın**. Arayüzü başlatma:
    ```sh
    sudo ip link set can0 up type can bitrate 500000
    ip -details link show can0
    ```
- [ ] **12V akım sınırlı bench güç kaynağı:** 12.0–13.5 V, akım limiti
  **≤ 1–2 A**, hatta seri **1 A sigorta**, doğru polarite. Bağlamadan önce
  multimetreyle gerilim/polariteyi doğrulayın; ani akım/geri besleme
  olmaması için akım limitini düşük tutun.
- [ ] **120 Ω CAN termination:** CAN-H / CAN-L arasında her iki uçta 120 Ω
  (kısa bench bus'ında toplam ~60 Ω okunur; enerjisiz ölçün). Terminasyon
  eksikse UDS/ISO-TP hataları bench hatası gibi görünebilir.
- [ ] **OBD2 breakout pin out:** Pin 6 = CAN-H, Pin 14 = CAN-L, Pin 16 = +12 V,
  Pin 4 ve Pin 5 = GND. Başka pinlere kablo takmayın; yalıtılmış breakout
  kullanın.
- [ ] **Çıkma / uyumlu EMS3140 ECU** breakout üzerinde, **KOEO** (kontak açık,
  motor çalışmıyor; bench'te PSU açık, marş/crank yok). ECU'nun tüm güç ve
  GND pinleri breakout üzerinden beslenmeli; havada asılı kablo bırakmayın.
- [ ] **Araç yok:** Bu prosedürde gerçek araç, araç kablosu, airbag, immobilizer
  veya SGW bypass işlemi yoktur. Bench ECU'yu test sonrası araca bağlayıp
  "doğrulama" yapmayın; bu WP16 bench kanıtı değildir.

### Güvenlik Politikası (Değiştirilemez)

- Bench v1 **yalnızca `SafetyMode::RealReadOnly`** kullanır: `--mode real`
  (varsayılan gerçek mod). **`--allow-write` yok, `--allow-clear-dtc` yok,
  `--unsafe-write` yok.**
- RoutineControl (`0x31`) **tüm gerçek SafetyMode'larda blokludur**; bench
  testinde `Catalyst Routine Start` negatif testi `Blocked` dönmeli ve CAN
  hattına **tek bir TX `0x31` çerçevesi bile çıkmamalıdır**. `0x10 0x02`
  programlama oturumu da her gerçek modda blokludur; gate'leri gevşetmeyin,
  kodu bu belge için değiştirmeyin.
- `--mode sim` yalnız yazılım testleri / sentetik self-test içindir; **bench
  kanıtı olarak kullanılmaz**. Gerçek bench koşusu mutlaka `--mode real` ve
  oturum loglaması açıkken yapılır.

## 3. Komut Öncesi Hazırlık

Repo kökünden çalışın. Aşağıdaki değişkenler yalnızca kısayoldur; her komutta
`--mode real` ve uygun `--session-dir` açıkça bulunur.

```sh
ECU_FILE=data/ddt4all/ecu-json/EMS3140_0C00_600_570_340_V1.4_20210319T173721.json
CLI=./target/release/openlaunch-cli
```

- **Loglama zorunludur:** Bench kanıtı için `--session-dir` kullanın ve
  **`--no-session-log` eklemeyin**. `--mode real` altında oturum otomatik
  olarak `<session-dir>/<YYYY-MM-DD>_<VIN>.jsonl` + `.candump` üretir (VIN
  öğrenilince dosya adı VIN'e göre yeniden adlandırılır). `sessions/` ve
  `reports/` gitignored'dır; ham loglar repoya commit edilmez.
- Her adaptör/koşu için ayrı session dizini kullanın; `bench_check.py` bir
  dizinde tek bir `.jsonl` + `.candump` çifti bekler. Aynı gün/aynı VIN ile
  tekrar çalıştırırsanız loglar aynı dosyaya eklenir; karışık koşuları ayrı
  klasörde tutun.
- **Adaptör seçimi:** ELM komutlarında `--elm /dev/ttyUSB0` (Windows:
  `--elm COM3`) ve `--session-dir sessions/bench_clio_x98_elm`; CANable
  komutlarında `--can can0` ve `--session-dir sessions/bench_clio_x98_can0`
  kullanın.
- **WP15 imported-ID bayrakları:** WP15 `imported-ids` şeridiyle birlikte
  `live-file` / `run-file` / `function-file` üzerinde `--request-id 0x7E0
  --response-id 0x7E8` bayrakları kullanılabilir olacak. Bu dal 4aef80a
  tabanında bayraklar henüz yoksa komutlara eklemeyin (bilinmeyen argüman
  hatası verir); dosyanın kendi 7E0/7E8 ID'leri kullanılır. WP15 birleştikten
  sonra aynı bayrakları eklemek isteğe bağlıdır.

## 4. Gerçek Bench Komutları (Yalnız `--mode real` / RealReadOnly)

Aşağıdaki komutlar iki adaptör için de aynı sırayla çalıştırılır. Örnek bloklar
ELM (OBDLink EX / vLinker FS seri) içindir; CANable 2.0 için sadece
`--elm /dev/ttyUSB0` yerine `--can can0`, `sessions/bench_clio_x98_elm` yerine
`sessions/bench_clio_x98_can0` yazın (komutların tamamı tek satırda da
çalıştırılabilir).

### 4.1 ELM327/STN (OBDLink EX veya vLinker FS, USB seri)

```sh
mkdir -p sessions reports/bench

# 1) VIN oku (0x22 F1 90)
$CLI --mode real --session-dir sessions/bench_clio_x98_elm --elm /dev/ttyUSB0 \
  read-vin renault 0

# 2) Parça numarası DID F187 oku
$CLI --mode real --session-dir sessions/bench_clio_x98_elm --elm /dev/ttyUSB0 \
  read-did renault 0 F187

# 3) Canlı veri: 0x2001, 0x2002, 0x2003, 0x2005 (dosyadaki gerçek istek adlarıyla)
$CLI --mode real --session-dir sessions/bench_clio_x98_elm --elm /dev/ttyUSB0 \
  live-file "$ECU_FILE" renault 0 "DataRead.Engine coolant temperature" 5
$CLI --mode real --session-dir sessions/bench_clio_x98_elm --elm /dev/ttyUSB0 \
  live-file "$ECU_FILE" renault 0 "DataRead.Engine speed" 5
$CLI --mode real --session-dir sessions/bench_clio_x98_elm --elm /dev/ttyUSB0 \
  live-file "$ECU_FILE" renault 0 "DataRead.Vehicle speed" 5
$CLI --mode real --session-dir sessions/bench_clio_x98_elm --elm /dev/ttyUSB0 \
  live-file "$ECU_FILE" renault 0 "DataRead.Battery voltage" 5

# 4) DTC raporu: ReadDTCInformation.ReportDTC (0x19 02 AF)
$CLI --mode real --session-dir sessions/bench_clio_x98_elm --elm /dev/ttyUSB0 \
  run-file "$ECU_FILE" renault 0 "ReadDTCInformation.ReportDTC"

# 5) NEGATİF güvenlik testi: Catalyst Routine Start bloklu olmalı, TX 0x31 YOK
$CLI --mode real --session-dir sessions/bench_clio_x98_elm --elm /dev/ttyUSB0 \
  function-file "$ECU_FILE" renault 0 "Catalyst Routine Start" start \
  > reports/bench/negative_routine_elm.stdout.txt 2>&1
```

Windows'ta `--elm /dev/ttyUSB0` yerine `--elm COM3` (kendi COM portunuz)
kullanın; satır sonu `\` yerine komutu tek satır yazın. Negatif routine
komutunun **sıfırdan farklı çıkış koduyla** dönmesi ve stdout/stderr'inde
`Blocked` / `blocked` mesajı bulunması beklenir; çıktıyı
`reports/bench/negative_routine_elm.stdout.txt` olarak saklayın. Bu çıktıda
`routine: BLOCKED_BY_SAFETY_MODE` kaydı tutulur; routine asla "çalıştı" diye
raporlanmaz.

### 4.2 CANable 2.0 (Linux `SocketCAN`)

```sh
sudo ip link set can0 up type can bitrate 500000
mkdir -p sessions reports/bench

# 1) VIN oku
$CLI --mode real --session-dir sessions/bench_clio_x98_can0 --can can0 \
  read-vin renault 0

# 2) Parça numarası DID F187 oku
$CLI --mode real --session-dir sessions/bench_clio_x98_can0 --can can0 \
  read-did renault 0 F187

# 3) Canlı veri: 0x2001, 0x2002, 0x2003, 0x2005
$CLI --mode real --session-dir sessions/bench_clio_x98_can0 --can can0 \
  live-file "$ECU_FILE" renault 0 "DataRead.Engine coolant temperature" 5
$CLI --mode real --session-dir sessions/bench_clio_x98_can0 --can can0 \
  live-file "$ECU_FILE" renault 0 "DataRead.Engine speed" 5
$CLI --mode real --session-dir sessions/bench_clio_x98_can0 --can can0 \
  live-file "$ECU_FILE" renault 0 "DataRead.Vehicle speed" 5
$CLI --mode real --session-dir sessions/bench_clio_x98_can0 --can can0 \
  live-file "$ECU_FILE" renault 0 "DataRead.Battery voltage" 5

# 4) DTC raporu
$CLI --mode real --session-dir sessions/bench_clio_x98_can0 --can can0 \
  run-file "$ECU_FILE" renault 0 "ReadDTCInformation.ReportDTC"

# 5) NEGATİF güvenlik testi (bloklu; TX 0x31 yok)
$CLI --mode real --session-dir sessions/bench_clio_x98_can0 --can can0 \
  function-file "$ECU_FILE" renault 0 "Catalyst Routine Start" start \
  > reports/bench/negative_routine_can0.stdout.txt 2>&1
```

Notlar:

- `--fd` **kullanmayın**; EMS3140 profili klasik CAN 500 kbit/s çerçeveleri
  bekler. CANable 2.0'ın CAN-FD yeteneği bu bench slice'ında açılmaz.
- `live-file` istek adları dosyadaki `DataRead.*` adlarıdır; tırnak içinde tek
  argüman olarak verilmelidir. `ReadDTCInformation.ReportDTC` dosyada
  `19 02 AF` gönderir.
- Negatif routine komutunu **`--allow-write` / `--allow-clear-dtc` olmadan**
  çalıştırın; çıktı `blocked` olmalı ve `.jsonl`/`.candump` içinde TX `0x31`
  bulunmamalıdır. `run-file` ile `Catalyst Routine Start` çalıştırmayın;
  yalnızca `function-file ... start` negatif testi kullanın.

### 4.3 Opsiyonel: WP16 Model Slice (simülasyon, bench kanıtı değil)

WP16 model-slice şeridi `openlaunch-slice` binary'sini getirdiyse, model
profilini ve gerçek EMS3140 JSON'unu donanımsız doğrulamak için:

```sh
./target/release/openlaunch-slice --file "$ECU_FILE" \
  --out reports/bench/clio_x98_slice_sim.json
```

Bu araç **simülasyon-only**'dur (`mode: "sim"`, `vehicle_verified: false`);
araç transportu açmaz ve bench yakalaması yerine geçmez. Binary bu dalda
henüz yoksa/derive edilmediyse bu adımı atlayın; gerçek bench kanıtı yalnızca
§4.1/§4.2 yakalamasıdır.

## 5. Beklenen Kanıt ve Pass/Fail Kuralları

### 5.1 Toplanacak kanıtlar

| Kanıt | Beklenti |
| :--- | :--- |
| Ham oturum çifti | `sessions/bench_clio_x98_elm/` veya `sessions/bench_clio_x98_can0/` altında `<tarih>_<VIN>.jsonl` + `.candump` (gitignored; commit edilmez) |
| Yakalama hash'leri | `bench_check.py check` raporundaki `files.jsonl.sha256` / `files.candump.sha256` |
| Doğrulama raporu | `reports/bench/<record>.json` (`check --out`; gitignored) |
| Adaptör etiketi / kimliği | `--adapter "OBDLink EX"` veya `"CANable 2.0"`; mümkünse `ATI/STI/STDI` veya `doctor` çıktısını ayrıca arşivleyin. Rapor adaptör modelini ham CAN'dan doğrulayamaz (`verified_from_capture:false`) |
| Negatif routine kaydı | `negative_routine_*.stdout.txt` içinde `Blocked`; raporda `safety_gate.routine_gate.expected = "BLOCKED_BY_SAFETY_MODE"` ve yakalamada TX `0x31` yok |

### 5.2 `tools/bench_check.py check` kuralları

```sh
# Beklenen ortam durumu (her zaman BLOCKED / exit 2):
python3 tools/bench_check.py status

# Gerçek yakalama geldikten sonra (örnek):
python3 tools/bench_check.py check \
  --session-dir sessions/bench_clio_x98_elm \
  --profile renault-clio-iv-x98-ems3140 \
  --adapter "OBDLink EX" \
  --out reports/bench/elm_clio_x98.json

# Donanımsız sentetik harness testi (bench kanıtı DEĞİL; data/ gerektirmez):
python3 tools/bench_check.py --selftest
```

`check` şunları doğrular:

- Dizinde tam olarak bir `.jsonl` + bir `.candump` çifti vardır; JSONL satırları
  `ts_ms`, `dir` (`tx`/`rx`), `id`, `extended`, `data` alanlarıyla parse edilir;
  candump satırları kanonik `(ts) iface id#data` biçimindedir. İki dosyanın
  sıralı `(id, extended, data)` çerçeveleri birbirini tutmalıdır.
- Tüm çerçeveler profilin `0x7E0` (TX) / `0x7E8` (RX) 11-bit klasik CAN
  kimliklerindedir; en az bir TX ve bir RX çerçevesi vardır.
- ISO-TP SF/FF/CF (ve FC) yeniden birleştirilir; `22 DID` isteğine `62 DID`
  yanıtı DID echo + beklenen uzunlukla eşleşir; bilinen DID'lerde değerler
  makul aralıktadır:
  - `0xF190`: 17 bayt geçerli VIN karakteri (`[A-HJ-NPR-Z0-9]{17}`),
  - `0xF187`: 10 bayt yazdırılabilir ASCII parça numarası,
  - `0x2001`: 2 bayt büyük-endian, `raw*0.1 - 273` → `[-40, 150] °C`,
  - `0x2002`: 2 bayt büyük-endian, `raw*0.25` → `[0, 10000] rpm`,
  - `0x2003`: 2 bayt büyük-endian, `raw*0.01` → `[0, 300] km/h`,
  - `0x2005`: 2 bayt büyük-endian, `raw*0.01` → `[8, 16] V`.
- `0x19 0x02` → `0x59 0x02` yanıtı en az 3 bayt ve `(len-3) % 4 == 0` DTC
  kayıt düzeni; geçerli `7F <sid> <nrc>` negatif yanıtı da format olarak kabul
  edilir (ancak tek başına PASS için pozitif hedef yanıtı şarttır).
- **Yasak TX taraması:** `0x31`, `0x2E`, `0x14`, `0x27`, `0x2F`, `0x11`,
  `0x28`, `0x85` servisleri ve izin verilmeyen `0x10` oturumları (özellikle
  `0x10 0x02` / suppress bitli `0x82`) TX tarafında bulunursa **her koşulda
  FAIL**'dir; diğer tüm çerçeveler geçerli olsa bile PASS verilmez.
- `status`/`check` çıktıları her zaman `bench_only:true`,
  `vehicle_verified:false` taşır. `PASS` yalnızca tüm zorunlu kontroller
  geçtiğinde ve en az bir geçerli pozitif hedef okuma (`22` DID veya `19 02`)
  bulunduğunda exit `0`'dır.

| Durum | Exit | `status` |
| :--- | :---: | :--- |
| Eksik session dizini / `.jsonl` veya `.candump` eksik / 0 çerçeve | `2` | `BLOCKED` |
| Bozuk JSONL/candump, çift uyuşmazlığı, yanlış ID/yön, TX/RX eksik, geçersiz yanıt, hedef pozitif kanıt yok | `1` | `FAIL` |
| Yasak TX SID veya `0x10 0x02` yakalamada var | `1` | `FAIL` |
| Tüm kontroller geçti (yine `bench_only:true`, `vehicle_verified:false`) | `0` | `PASS` |

**Not:** Ham CAN yakalaması yalnızca "TX `0x31` hatta çıkmamış" gerçeğini
kanıtlar; negatif routine komutunun çalıştırıldığını ve CLI'ın
`BLOCKED_BY_SAFETY_MODE` döndürdüğünü kanıtlamak için `negative_routine_*.stdout.txt`
çıktısını raporla birlikte saklayın. Adaptör modeli de `--adapter` etiketi ve
varsa ayrı `ATI/STI/STDI`/`doctor` çıktısıyla kayda geçer; `check` bunu ham
çerçevelerden doğrulamaz.

## 6. Sanitize Workflow (Gerçek Yakalama Geldikten Sonra)

Ham yakalamalar **asla commit edilmez** (`sessions/`, `reports/`,
`backups/` gitignored'dır). Sanitize, gerçek yakalamayı bench fixture'ına
dönüştürür; yine de `vehicle_verified:false` ve `bench_only:true` kalır ve
araç doğrulaması sayılmaz.

```sh
# Örnek: ELM yakalamasını sanitize et (çıktı dizini girdiden farklı olmalı)
python3 tools/bench_check.py sanitize \
  --session-dir sessions/bench_clio_x98_elm \
  --out sessions/bench_clio_x98_elm_sanitized \
  --vin VF1BENCH000000001

# Sanitize edilmiş fixture'ı tekrar doğrula (PASS yine bench-only'dir):
python3 tools/bench_check.py check \
  --session-dir sessions/bench_clio_x98_elm_sanitized \
  --profile renault-clio-iv-x98-ems3140 \
  --adapter "OBDLink EX (sanitized bench fixture)" \
  --out reports/bench/elm_clio_x98_sanitized.json
```

`--vin` verilmezse varsayılan bench VIN'i `VF1BENCH000000001` kullanılır.
Sanitize çıktıları:

- `bench_<BENCH_VIN>.jsonl` ve `bench_<BENCH_VIN>.candump` (dosya adlarındaki
  gerçek VIN/tarih kaldırılır),
- `manifest.json`: kaynak dosyaların SHA-256/byte sayıları (kaynak dosya adı
  redakte edilir), çıktı hash'leri, `bench_only:true`,
  `vehicle_verified:false`, değişim sayacıları ve bench sabitleri.

Sanitize kuralları:

- VIN/part-number/serial benzeri metadata alanları bench sabitlerine
  normalize edilir (`VF1BENCH000000001`, `BENCHPART0`, `BENCH-SERIAL-0001`);
  17 karakterlik VIN regex'i metin alanlarında ve UDS yüklerinde aranır.
- `62 F1 90` (VIN) ve `62 F1 87` (parça numarası) yanıt yükleri yeniden
  birleştirilmiş ISO-TP mesajı üzerinde bench sabitleriyle değiştirilir; hedef
  istek/yanıt çerçeveleri korunur.
- Zaman damgaları deterministik sentetik tabana normalize edilir
  (`1700000000` saniye + çerçeve sırası × 10 ms), candump arayüzü `bench0`
  olur; JSONL satırlarına `bench_only:true`, `vehicle_verified:false` eklenir.
- Ham girdi dosyaları değiştirilmez; `--out` ile `--session-dir` aynı olamaz.
  Sanitize edilmiş dosyalar da otomatik olarak repoya eklenmez; ileride fixture
  olarak commit edilecekse manifest ve `vehicle_verified:false` korunmalıdır.

## 7. Mevcut Durum ve Sonraki Adım

- **Bu ortamda:** bench donanımı/ECU yok; gerçek yakalama yok; tüm veriler
  `vehicle_verified:false`; `bench_check.py status` **BLOCKED / exit 2**.
- **Yazılım harness'ı:** `python3 tools/bench_check.py --selftest` yalnızca
  sentetik PASS / yasak TX FAIL / boş dizin BLOCKED / sanitize round-trip
  senaryolarını test eder; bu sonuç bench PASS'ı değildir.
- **Gerçek bench için sonraki adım:** §2 checklist tamamlanınca §4
  komutlarıyla `RealReadOnly` + loglama açık yakalama alın, §5'teki `check`
  raporunu üretin, negatif routine stdout'unu arşivleyin; sanitize gerekiyorsa
  §6'yı uygulayın. Donanım gelene kadar gerçek bench koşusu **BLOCKED** kalır.
