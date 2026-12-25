//! Integration test for `dtc-code --auto9 <dir>` merging sibling local brand
//! DTC dictionaries while preserving single-file `--auto9 <file>` behavior.

use std::process::Command;

#[test]
fn dtc_code_auto9_dir_merges_sibling_local_brand_dtcs() {
    let root =
        std::env::temp_dir().join(format!("openlaunch-local-dtc-dirs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let official = root.join("automotive9");
    let hyundai = root.join("hyundai").join("dtc");
    let toyota = root.join("toyota").join("dtc");
    let mercedes = root.join("mercedes").join("dtc");
    let stellantis_fiat = root.join("stellantis").join("dtc").join("kierandrewett");
    let stellantis_psa = root.join("stellantis").join("dtc").join("pypsadiag");
    let ford = root.join("ford").join("dtc");
    let mazda = root.join("ford").join("dtc");
    for dir in [
        &official,
        &hyundai,
        &toyota,
        &mercedes,
        &stellantis_fiat,
        &stellantis_psa,
        &ford,
        &mazda,
    ] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(
        official.join("Fiat.json"),
        r#"{"P9100":"Official Fiat precedence","P9001":"Official Fiat only"}"#,
    )
    .unwrap();
    std::fs::write(
        hyundai.join("hyundai.json"),
        r#"{"codes":{"P9101":{"en":"Hyundai local heater fault"}}}"#,
    )
    .unwrap();
    std::fs::write(
        toyota.join("toyota.json"),
        r#"{"dtcs":{"P9102":"Toyota local BARO fault"}}"#,
    )
    .unwrap();
    std::fs::write(
        mercedes.join("mercedes.json"),
        r#"{"P9103":"Mercedes local pressure fault"}"#,
    )
    .unwrap();
    std::fs::write(
        stellantis_fiat.join("fiat.json"),
        r#"{"B9100":"Fiat local lock fault","P9100":"Local Fiat shadowed"}"#,
    )
    .unwrap();
    std::fs::write(
        stellantis_fiat.join("chrysler.json"),
        r#"{"B9102":"Chrysler local body fault"}"#,
    )
    .unwrap();
    std::fs::write(
        stellantis_psa.join("BSI.json"),
        r#"{"_comment":{"name":"ignore"},"B9101":{"name":"PSA local parking ECU"}}"#,
    )
    .unwrap();
    std::fs::write(
        ford.join("ford.json"),
        r#"{"B9103":"Ford local truck fault","B9104":"Ford local sync fault"}"#,
    )
    .unwrap();
    std::fs::write(
        mazda.join("mazda.json"),
        r#"{"B9104":"Mazda local body fault"}"#,
    )
    .unwrap();

    let run = |code: &str, path: &str| -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_openlaunch-cli"))
            .args(["dtc-code", code, "--auto9", path])
            .output()
            .expect("run openlaunch-cli dtc-code");
        assert!(
            output.status.success(),
            "dtc-code {code} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).expect("utf-8 cli stdout")
    };

    let auto9 = official.to_string_lossy().to_string();

    let out = run("P9101", &auto9);
    assert!(out.contains("\"known\":true"), "{out}");
    assert!(out.contains("\"dtc_source\":\"auto9:Hyundai\""), "{out}");
    assert!(
        out.contains("\"description\":\"Hyundai local heater fault\""),
        "{out}"
    );
    assert!(
        out.contains(
            "{\"manufacturer\":\"Hyundai\",\"description\":\"Hyundai local heater fault\"}"
        ),
        "{out}"
    );

    let out = run("P9102", &auto9);
    assert!(out.contains("\"dtc_source\":\"auto9:Toyota\""), "{out}");
    assert!(
        out.contains("\"description\":\"Toyota local BARO fault\""),
        "{out}"
    );

    let out = run("P9103", &auto9);
    assert!(out.contains("\"dtc_source\":\"auto9:Mercedes\""), "{out}");
    assert!(
        out.contains("\"description\":\"Mercedes local pressure fault\""),
        "{out}"
    );

    let out = run("B9100", &auto9);
    assert!(out.contains("\"dtc_source\":\"auto9:Fiat\""), "{out}");
    assert!(
        out.contains("\"description\":\"Fiat local lock fault\""),
        "{out}"
    );

    let out = run("B9102", &auto9);
    assert!(out.contains("\"dtc_source\":\"auto9:Chrysler\""), "{out}");
    assert!(
        out.contains("\"description\":\"Chrysler local body fault\""),
        "{out}"
    );

    let out = run("B9103", &auto9);
    assert!(out.contains("\"dtc_source\":\"auto9:Ford\""), "{out}");

    // Local Mazda dictionaries are isolated under Mazda (not Ford) and
    // Ford's same-code entry wins only inside the Ford dictionary.
    let out = run("B9104", &auto9);
    assert!(out.contains("\"dtc_source\":\"auto9:Ford\""), "{out}");
    let mazda_row =
        "{\"manufacturer\":\"Mazda\",\"description\":\"Mazda local body fault\"}";
    assert!(out.contains(mazda_row), "{out}");

    // B9101 lives in stellantis/dtc/pypsadiag, merged under the
    // Peugeot/Citroen/DS aliases (not Fiat).
    let out = run("B9101", &auto9);
    assert!(out.contains("\"known\":true"), "{out}");
    assert!(out.contains("\"dtc_source\":\"auto9:Citroen\""), "{out}");
    assert!(
        out.contains("\"description\":\"PSA local parking ECU\""),
        "{out}"
    );
    for manufacturer in ["Citroen", "DS", "Peugeot"] {
        let row = format!(
            "{{\"manufacturer\":\"{manufacturer}\",\"description\":\"PSA local parking ECU\"}}"
        );
        assert!(out.contains(&row), "missing {manufacturer} in {out}");
    }
    assert!(
        !out.contains("{\"manufacturer\":\"Fiat\",\"description\":\"PSA local parking ECU\"}"),
        "{out}"
    );

    // Official Fiat entry wins over the local duplicate.
    let out = run("P9100", &auto9);
    assert!(out.contains("\"dtc_source\":\"auto9:Fiat\""), "{out}");
    assert!(
        out.contains("\"description\":\"Official Fiat precedence\""),
        "{out}"
    );
    assert!(!out.contains("Local Fiat shadowed"), "{out}");

    // Single-file --auto9 keeps Auto9Db::load behavior (no sibling merge).
    let file = official.join("Fiat.json").to_string_lossy().to_string();
    let out = run("P9100", &file);
    assert!(out.contains("\"dtc_source\":\"auto9:Fiat\""), "{out}");
    assert!(
        out.contains("\"description\":\"Official Fiat precedence\""),
        "{out}"
    );
    let out = run("B9100", &file);
    assert!(out.contains("\"auto9_matches\":[]"), "{out}");
    assert!(!out.contains("Fiat local lock fault"), "{out}");
    assert!(!out.contains("PSA local parking ECU"), "{out}");

    let _ = std::fs::remove_dir_all(&root);
}
