# Almanya'da Yaşamanın Büyük Kozu — Pratik `Kleingewerbe` + `USt-IdNr.` + Resmi AB OEM PassThru Rehberi

> **Tarih:** 2026-12-28  
> **Not:** Bu rehber genel teknik/idari bilgilendirmedir (vergi/hukuk danışmanlığı yerine geçmez). Tüm resmi bağlantılar halka açık devlet/OEM portallarıdır.

---

## 1. Neden Almanya'da Büyük Avantajın Var?

AB **EU 2018/858 (Right to Repair / RMI)** yasası gereği tüm otomobil üreticileri, geçerli AB işletme kaydına (`DE... USt-IdNr.`) sahip yazılım geliştiricilere ve bağımsız servislere:
- **Saatlik / günlük düşük ücretle (`7 € – 46 €`)** resmi OEM teşhis/kodlama portallarını,
- **Kendi tek-kutu `J2534-2 + D-PDU` kablomuzla** (`Scanmatik 3` veya `Topdon RLink J2534`) resmi sunucu imzasını (`BMW NCD 2.0`, `VW SFD1/SFD2`, `Ford FDRS`, `Toyota GTS+`, `PSA DiagBox`),
- **AB içi distribütörlerden `%0 KDV` (`Reverse Charge`)** ile donanım alımını (**`Scanmatik 3` anında `~470 € → ~398 €`!**) açar.

---

## 2. Adım Adım Pratik Kurulum (Toplam ~20–65 € Tek Seferlik)

### Adım 1 — `Kleingewerbe / Nebengewerbe` Kaydı (`Gewerbeanmeldung`)
- **Nereye:** Yaşadığın şehrin **`Gewerbeamt`** portalı (çoğu Alman şehrinde online: [service.berlin.de](https://service.berlin.de/dienstleistung/121921/) / [muenchen.de](https://stadt.muenchen.de/service/info/hauptabteilung-ii-buergerangelegenheiten/1075126/) / kendi şehrinin *"Gewerbeanmeldung online"* sayfası).
- **Ücret:** Tek seferlik **`20 € – 65 €`** (şehre göre değişir).
- **Çok Kritik Faaliyet Tanımı (*Tätigkeitsbeschreibung*):**
  > **`Entwicklung von Kfz-Diagnosesoftware, elektronische Fahrzeugdatenanalyse und IT-Dienstleistungen`**  
  *(Bu ifade "Mekanik tamirhane / Kfz-Meisterbetrieb" **değildir**; dolayısıyla **Meisterpflicht (HwO)** veya usta belgesi şartını **tetiklemez**!)*
- **Vergi Rejimi:** **`§ 19 UStG` (*Kleinunternehmerregelung*)** seçebilirsin — yıllık ciro sınırı altında olduğun sürece aylık KDV beyannamesiyle uğraşmazsın.

### Adım 2 — Ücretsiz Alman `USt-IdNr.` (`DE123456789`) Alma
- `Gewerbeanmeldung` onaylandıktan sonra **`ELSTER`** üzerinden *Fragebogen zur steuerlichen Erfassung* formunu doldur ([elster.de](https://www.elster.de/)), veya mevcut `Steuernummer`'ınla doğrudan **`BZSt`**'den **ücretsiz** `USt-IdNr.` iste:
  - **Resmi Link:** [bzst.de — Vergabe der USt-IdNr.](https://www.bzst.de/DE/Unternehmen/Identifikationsnummern/USt-IdNr/Vergabe_USt-IdNr/vergabe_ust_idnr_node.html)
- **Not:** Bu numara **sadece AB içi B2B alım** (ör. `scanmatik.pro` İspanya → Almanya `%0 KDV`!) ve OEM portal işletme doğrulaması içindir.

### Adım 3 — Donanımda Anında ~72 € Tasarruf (`Reverse Charge`)
- **`Scanmatik 3`** alırken **`scanmatik.pro`** (İspanya) veya **`ecutools.eu`** (Estonya) / Polonya resmi AB distribütörlerinde `DE... USt-IdNr.` girdiğinde **`%0 KDV` (Innergemeinschaftliche Lieferung)** uygulanır:
  - Liste fiyatı: `~467 € – 474 €` → **`USt-IdNr.` ile: `~395 € – 402 €`** (`Gewerbeanmeldung` ücretini ilk alışverişte amorti eder!).

---

## 3. Resmi AB OEM PassThru Portalları, Fiyatlar ve Doğrudan Linkler

| Marka | Resmi Portal | Kayıt Şartı | Kısa Dönem Ücreti (Net) | `Scanmatik 3` / `RLink` İle Ne Açar? |
|---|---|---|---|---|
| **Toyota / Lexus** | [toyota-tech.eu](https://www.toyota-tech.eu/) | Bireysel (`Privatperson`) yeterli! | **`7 € / 1 Gün`** (`15 € / 1 Hafta`) | `GTS+` tam teşhis, ABS hava alma, hibrit/DPF/enjektör rutinleri |
| **BMW / MINI** | [aos.bmwgroup.com](https://aos.bmwgroup.com/) | Bağımsız işletme (`USt-IdNr.`) | **`9 € / 1 Saat` · `19 € / 1 Gün`** | **`ISTA`** canlı teşhis + **`Secure Coding 2.0 / NCD 2.0` imzalı kodlama!** |
| **VW / Audi / Škoda / SEAT** | [erwin.vwgroup-datahub.com](https://erwin.vwgroup-datahub.com/) | RMI şema: bireysel; **`ODIS-S` + `SFD1/SFD2`:** kurumsal `One Business ID` | RMI: **`7 € / 1 Saat` · `30 € / 1 Gün`** | `ODIS-S` + resmi **`SFD1 + SFD2`** (kodlama için `SERMI` **gerekmez**!) |
| **Ford** | [fordserviceinfo.com](https://www.fordserviceinfo.com/) | Bağımsız işletme / kayıt | **`~18,38 € / 48 Saat`** | `FDRS` / `IDS` (`2024+` CAN-FD Transit/Ranger dahil) |
| **PSA / Opel (Stellantis)** | [public.servicebox.peugeot.com](https://public.servicebox.peugeot.com/) | Bağımsız işletme | Doküman `~9,50 €/saat` · **`DiagBox` Token `~46 € / VIN (7 Gün)`** | Resmi online telekodlama & 2020+ BSI/NAC SGW |
| **Fiat / Alfa / Jeep (FCA)** | [technicalinformation.fiat.com](https://technicalinformation.fiat.com/) | Bağımsız işletme / IOP | 1 saat / 24 saatlik bilet | `wiTECH 2.0` EU (J2534) |
| **Mercedes-Benz** | [b2bconnect.mercedes-benz.com](https://b2bconnect.mercedes-benz.com/) | KDV kayıtlı işletme | **`~180 €/yıl baz` + `~19 €/kredi`** | `XENTRY Pass Thru EU` + `ZenZefi` |
| **Renault / Dacia** | [asos.renault.com](https://asos.renault.com/) | AB KDV + `RNET` USB token (`~34–290 €`) | 1 günlük bilet | `CLIP` / `ADT` (`2024+` yeni araçlar) |

> **Sadece İmmobilizer / Anahtar Kodlama İçin `SERMI`:** Normal teşhis, arıza okuma/silme, DPF/enjektör/EPB ve **`SFD1/SFD2` kodlama** için **`SERMI`** (~399–750 € / 5 yıl, TÜV/DEKRA) **gerekmez**. `SERMI` yalnızca hırsızlık-önleme (`WFS`/anahtar/kontak) içindir.

---

## 4. Pratik Günlük İş Akışı (OpenLaunch-TR + Tek Kutu + OEM PassThru)

1. **Günlük işlerin %95'i (0 €):** OpenLaunch-TR + kendi tek kutumuz (`Scanmatik 3` veya ileride `OpenLaunch-VCI v1`) → çevrimdışı, Türkçe, sınırsız okuma/silme/canlı veri/debug/veri toplama.
2. **Sadece 2024–2026 imzalı işlem gereken %5'lik durum:** Aynı kabloyu çıkarmadan ilgili OEM'in 1 saatlik/günlük PassThru biletini aç → işlemi yap → **OBD2 Y-kablo** ile OpenLaunch-TR pasif dinleyicisi açıkken hangi `0x22`/`0x2F`/`0x31` komutlarının geçtiğini `sessions/` kara kutusuna otomatik kaydet!
