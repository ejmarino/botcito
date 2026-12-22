//! The keys Botcito trusts for its updates, and checking a details file's
//! signature with them (design D2, D3 of `signed-updates`).

include!(concat!(env!("OUT_DIR"), "/update_keys.rs"));

/// The keys compiled in from `keys/update-keys.pub` and, in debug builds
/// only, the one in `BOTCITO_UPDATE_TEST_KEY` (for fake releases).
pub fn trusted() -> Vec<String> {
    #[allow(unused_mut)]
    let mut keys: Vec<String> = UPDATE_KEYS.iter().map(|k| k.to_string()).collect();
    #[cfg(debug_assertions)]
    if let Ok(key) = std::env::var("BOTCITO_UPDATE_TEST_KEY") {
        let key = key.trim().to_string();
        if super::keys::public_key_id(&key).is_some() {
            keys.push(key);
        }
    }
    keys
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::sigcheck::{self, SigError};
    use super::*;

    /// A throwaway Ed25519 key pair: (public key base64, secret key).
    pub fn throwaway() -> (String, minisign::SecretKey) {
        let kp = minisign::KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519)
            .unwrap();
        (kp.pk.to_base64(), kp.sk)
    }

    /// The signature file of `data` by `sk`.
    pub fn sign(data: &[u8], sk: &minisign::SecretKey) -> String {
        minisign::sign(None, sk, data, Some("botcito-update.json test"), None)
            .unwrap()
            .into_string()
    }

    #[test]
    fn signatures() {
        let (signing, signing_sk) = throwaway();
        let (recovery, recovery_sk) = throwaway();
        let (_, stranger_sk) = throwaway();
        let trusted = vec![signing.clone(), recovery.clone()];
        let data = br#"{"schema":1}"#;
        let by = |sk| sign(data, sk);
        let id =
            |pk: &str| super::super::keys::id_hex(&super::super::keys::public_key_id(pk).unwrap());

        assert_eq!(
            sigcheck::verify(data, by(&signing_sk).as_bytes(), &trusted),
            Ok(id(&signing))
        );
        // The recovery key alone is enough.
        assert_eq!(
            sigcheck::verify(data, by(&recovery_sk).as_bytes(), &trusted),
            Ok(id(&recovery))
        );
        // One byte changed.
        let changed = br#"{"schema":2}"#;
        assert_eq!(
            sigcheck::verify(changed, by(&signing_sk).as_bytes(), &trusted),
            Err(SigError::Invalid(id(&signing)))
        );
        // A key that is not trusted.
        assert!(matches!(
            sigcheck::verify(data, by(&stranger_sk).as_bytes(), &trusted),
            Err(SigError::UnknownKey(_))
        ));
        // Two blocks during a rotation: an unknown one and a trusted one.
        let two = format!("{}{}", by(&stranger_sk), by(&recovery_sk));
        assert_eq!(
            sigcheck::verify(data, two.as_bytes(), &trusted),
            Ok(id(&recovery))
        );
        // Rubbish.
        assert!(matches!(
            sigcheck::verify(data, b"nothing", &trusted),
            Err(SigError::Malformed(_))
        ));
        // No keys at all (a build before the owner made them) trusts nothing.
        assert!(sigcheck::verify(data, by(&signing_sk).as_bytes(), &[]).is_err());
    }

    #[test]
    fn compiled_keys_are_valid() {
        for k in UPDATE_KEYS {
            assert!(super::super::keys::public_key_id(k).is_some(), "{k}");
        }
    }
}
