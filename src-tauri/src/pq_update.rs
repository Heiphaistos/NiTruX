//! Couche post-quantique de la mise à jour (modèle commun, copié dans chaque appli Tauri).
//!
//! Le plugin Tauri vérifie l'installeur avec minisign (Ed25519). On ajoute une SECONDE signature, ML-DSA-65 (FIPS 204) :
//! `latest.json` porte un champ `pq_signature` = signature ML-DSA du message canonique ci-dessous (version, et pour chaque
//! plateforme : url + signature minisign de l'installeur). Une mise à jour n'est acceptée que si les DEUX tiennent : un
//! ordinateur quantique qui casserait Ed25519 ne peut pas forger de mise à jour (il changerait la signature minisign du
//! manifeste, donc invaliderait la signature ML-DSA). Signature faite en CI (scripts/sign-update-pq.mjs).
use base64::Engine;
use fips204::ml_dsa_65;
use fips204::traits::{SerDes, Verifier};
use serde_json::Value;

/// Clé publique ML-DSA-65 de cette appli (base64). La clé privée est le secret CI `UPDATE_SIGNING_KEY_PQ`.
const PUBLIC_KEY_B64: &str = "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";
/// Séparation de domaine : une signature d'une autre appli ou d'un autre usage ne passe pas.
const DOMAIN: &str = "forge update pq1|nitrux\n";

/// Message canonique signé : identique à scripts/sign-update-pq.mjs.
pub fn canonical_message(manifest: &Value) -> Option<String> {
    let version = manifest.get("version")?.as_str()?;
    let mut lines: Vec<String> = Vec::new();
    for (platform, entry) in manifest.get("platforms")?.as_object()? {
        lines.push(format!("{platform}|{}|{}", entry.get("url")?.as_str()?, entry.get("signature")?.as_str()?));
    }
    if lines.is_empty() {
        return None;
    }
    lines.sort();
    Some(format!("{DOMAIN}version:{version}\n{}\n", lines.join("\n")))
}

fn verify_with(public_key_b64: &str, message: &[u8], signature_b64: &str) -> Result<(), String> {
    let b64 = base64::engine::general_purpose::STANDARD;
    let pk_bytes: [u8; ml_dsa_65::PK_LEN] = b64
        .decode(public_key_b64.trim())
        .map_err(|_| "clé publique post-quantique illisible".to_string())?
        .try_into()
        .map_err(|_| "clé publique post-quantique de mauvaise taille".to_string())?;
    let sig: [u8; ml_dsa_65::SIG_LEN] = b64
        .decode(signature_b64.trim())
        .map_err(|_| "signature post-quantique illisible".to_string())?
        .try_into()
        .map_err(|_| "signature post-quantique de mauvaise taille".to_string())?;
    let pk = ml_dsa_65::PublicKey::try_from_bytes(pk_bytes).map_err(|_| "clé publique post-quantique invalide".to_string())?;
    if pk.verify(message, &sig, &[]) { Ok(()) } else { Err("signature post-quantique invalide".to_string()) }
}

/// Vérifie le manifeste de mise à jour (tel que le plugin l'a reçu : `update.rawJson`) avec la clé embarquée.
pub fn verify_manifest(manifest: &Value) -> Result<(), String> {
    verify_manifest_with(PUBLIC_KEY_B64, manifest)
}

fn verify_manifest_with(public_key_b64: &str, manifest: &Value) -> Result<(), String> {
    let sig = manifest.get("pq_signature").and_then(Value::as_str).ok_or("signature post-quantique absente : mise à jour refusée")?;
    let message = canonical_message(manifest).ok_or("manifeste de mise à jour incomplet")?;
    verify_with(public_key_b64, message.as_bytes(), sig)
}

/// Vérifie un fichier isolé (ex. exe portable) : la signature couvre `DOMAIN + nom + SHA-256` (hex minuscule).
#[allow(dead_code)] // utilisée seulement par les applis qui ont un exécutable portable
pub fn verify_file(name: &str, sha256_hex: &str, signature_b64: &str) -> Result<(), String> {
    let message = format!("{DOMAIN}file:{name}\nsha256:{}\n", sha256_hex.to_ascii_lowercase());
    verify_with(PUBLIC_KEY_B64, message.as_bytes(), signature_b64)
}

/// Commande Tauri : à appeler depuis le front AVANT de proposer ou de télécharger la mise à jour.
#[tauri::command]
pub fn update_verify_pq(raw: Value) -> Result<(), String> {
    verify_manifest(&raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fips204::traits::Signer;
    use serde_json::json;

    fn signed(manifest: &mut Value) -> String {
        let (pk, sk) = ml_dsa_65::try_keygen().unwrap();
        let msg = canonical_message(manifest).unwrap();
        let sig = sk.try_sign(msg.as_bytes(), &[]).unwrap();
        let b64 = base64::engine::general_purpose::STANDARD;
        manifest["pq_signature"] = json!(b64.encode(sig));
        b64.encode(pk.into_bytes())
    }

    fn sample() -> Value {
        json!({ "version": "1.2.3", "notes": "x", "platforms": {
            "windows-x86_64": { "url": "https://example.test/a.exe", "signature": "SIGA" },
            "linux-x86_64": { "url": "https://example.test/a.AppImage", "signature": "SIGB" } } })
    }

    #[test]
    fn accepts_a_signed_manifest_and_ignores_extra_fields() {
        let mut m = sample();
        let pk = signed(&mut m);
        m["notes"] = json!("changed notes are not covered");
        assert!(verify_manifest_with(&pk, &m).is_ok());
    }

    #[test]
    fn refuses_tampering() {
        let mut m = sample();
        let pk = signed(&mut m);
        for edit in [
            |v: &mut Value| v["version"] = json!("9.9.9"),
            |v: &mut Value| v["platforms"]["windows-x86_64"]["url"] = json!("https://evil.test/a.exe"),
            |v: &mut Value| v["platforms"]["windows-x86_64"]["signature"] = json!("EVIL"),
            |v: &mut Value| { v["platforms"]["mac"] = json!({"url": "u", "signature": "s"}); },
        ] {
            let mut t = m.clone();
            edit(&mut t);
            assert!(verify_manifest_with(&pk, &t).is_err());
        }
    }

    #[test]
    fn refuses_missing_wrong_or_garbage_signature() {
        let mut m = sample();
        let pk = signed(&mut m);
        let mut none = m.clone();
        none.as_object_mut().unwrap().remove("pq_signature");
        assert!(verify_manifest_with(&pk, &none).is_err());
        let mut junk = m.clone();
        junk["pq_signature"] = json!("not base64 !!");
        assert!(verify_manifest_with(&pk, &junk).is_err());
        let mut other = sample();
        let other_pk = signed(&mut other);
        assert!(verify_manifest_with(&other_pk, &m).is_err(), "signature d'une autre clé");
    }

    #[test]
    fn shipped_key_rejects_a_test_signature() {
        let mut m = sample();
        signed(&mut m);
        assert!(verify_manifest(&m).is_err());
    }
}
