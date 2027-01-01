//! A Mac user can install editors independently. The publisher signs each role,
//! digest, SDK build, code identifier and exact path *relative to the suite*.
//! The local, unsigned choice of home directory is never read from the receipt.
use super::{denied, Registry};
use ed25519_dalek::{Signature, VerifyingKey};
use std::{
    collections::HashSet,
    io,
    path::{Component, Path},
};

const CORE: [&str; 3] = ["manager", "broker", "help-runtime"];

pub(super) fn load(bytes: &[u8], key: &VerifyingKey, home: &Path) -> io::Result<Registry> {
    let mut record = crate::wire::parse(bytes)?;
    let rows = record
        .get_mut("builds")
        .and_then(|v| v.as_array_mut())
        .ok_or_else(denied)?;
    if !(3..=7).contains(&rows.len()) {
        return Err(denied());
    }
    let mut proofs = Vec::with_capacity(rows.len());
    for row in rows {
        let proof = row
            .as_object_mut()
            .and_then(|obj| obj.remove("proof"))
            .ok_or_else(denied)?;
        let proof = hex::decode(proof.as_str().ok_or_else(denied)?).map_err(|_| denied())?;
        proofs.push(Signature::from_slice(&proof).map_err(|_| denied())?);
    }
    let reg: Registry = serde_json::from_value(record)?;
    let base = home.join("Applications/Neural Creative Suite");
    let mut roles = HashSet::new();
    let mut paths = HashSet::new();
    let mut core_version = None;
    if !home.is_absolute() || reg.domain != "stable" {
        return Err(denied());
    }
    for (build, proof) in reg.builds.iter().zip(proofs) {
        let role = build.role.as_str();
        if !matches!(
            role,
            "manager" | "broker" | "help-runtime" | "chroma" | "vektor" | "audacity" | "ovp"
        ) || !roles.insert(role)
            || !paths.insert(&build.path)
        {
            return Err(denied());
        }
        let suffix = build.path.strip_prefix(&base).map_err(|_| denied())?;
        let relative = suffix.to_str().ok_or_else(denied)?;
        let (version, identifier) = build.version.split_once('@').ok_or_else(denied)?;
        if suffix
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
            || build.path.as_os_str() != base.join(suffix).as_os_str()
            || relative.chars().any(char::is_control)
            || version.is_empty()
            || identifier.is_empty()
            || !version
                .bytes()
                .all(|c| c.is_ascii_digit() || b".+".contains(&c))
            || !identifier
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c))
            || build.sha256.len() != 64
            || !build.sha256.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(denied());
        }
        let message = format!(
            "NeuralHub-Role-v1\n{role}\n{relative}\n{}\n{}\n",
            build.sha256, build.version
        );
        key.verify_strict(message.as_bytes(), &proof)
            .map_err(|_| denied())?;
        if CORE.contains(&role) && *core_version.get_or_insert(version) != version {
            return Err(denied());
        }
    }
    if !CORE.iter().all(|role| roles.contains(role)) {
        return Err(denied());
    }
    Ok(reg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::{json, Value};

    #[test]
    fn individual_receipts_bind_path_role_hash_and_release() {
        let signer = SigningKey::from_bytes(&[42; 32]);
        let key = signer.verifying_key();
        let home = std::env::temp_dir();
        let entry = |role: &str, sdk: &str| {
            let relative = format!("Test.app/Contents/MacOS/{role}");
            let path = home
                .join("Applications/Neural Creative Suite")
                .join(&relative);
            let hash = "a5".repeat(32);
            let version = format!("{sdk}@studio.neural.{role}");
            let message = format!("NeuralHub-Role-v1\n{role}\n{relative}\n{hash}\n{version}\n");
            json!({"role":role, "path":path, "sha256":hash, "version":version,
                "proof":hex::encode(signer.sign(message.as_bytes()).to_bytes())})
        };
        let ok = |value: &Value| load(value.to_string().as_bytes(), &key, &home).is_ok();
        let mut reg = json!({"domain":"stable","builds":CORE.map(|r| entry(r, "0.2.0+10"))});
        assert!(ok(&reg));
        reg["builds"]
            .as_array_mut()
            .unwrap()
            .push(entry("ovp", "0.2.0+11"));
        assert!(ok(&reg));
        for (field, value) in [
            ("role", json!("chroma")),
            ("path", json!(home.join("other"))),
            ("sha256", json!("ff".repeat(32))),
            ("version", json!("0.2.0+10@studio.neural.fake")),
            ("proof", json!("00".repeat(64))),
            ("proof", Value::Null),
            ("extra", json!(1)),
        ] {
            let mut bad = reg.clone();
            bad["builds"][3][field] = value;
            assert!(!ok(&bad), "{field}");
        }
        for replacement in [
            entry("broker", "0.2.0+11"),
            entry("ovp", "0.2.0+10"),
            entry("unknown", "0.2.0+10"),
        ] {
            let mut bad = reg.clone();
            bad["builds"][1] = replacement;
            assert!(!ok(&bad));
        }
        reg["builds"].as_array_mut().unwrap().remove(0);
        assert!(!ok(&reg));
    }
}
