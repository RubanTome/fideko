//! User accounts for the self-hosted server. An account is a profile with a
//! username and a mandatory password: it keeps the profile's own database,
//! credentials and files, so one account can never select another's data.

use super::registry::{
    atomic_write, new_lock_record, remove_owned_path, storage_error, storage_io_error,
    validate_name,
};
use super::*;

pub const ACCOUNT_MIN_PASSWORD_LENGTH: usize = 8;
pub const PROFILE_PHOTO_MAX_BYTES: usize = 256 * 1024;

pub(super) fn normalize_username(value: &str) -> ProfileResult<String> {
    let username = value.trim().to_ascii_lowercase();
    if !(3..=32).contains(&username.len())
        || !username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err(ProfileError::InvalidUsername);
    }
    Ok(username)
}

fn validate_account_password(password: &str) -> ProfileResult<()> {
    if password.chars().count() < ACCOUNT_MIN_PASSWORD_LENGTH {
        return Err(ProfileError::Invalid(format!(
            "Use at least {ACCOUNT_MIN_PASSWORD_LENGTH} characters for your password."
        )));
    }
    Ok(())
}

/// The formats the browser can produce from its re-encoded crop. Anything that
/// could carry script, such as SVG, is refused.
fn photo_media_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

impl ProfileRegistry {
    pub fn account_id(&self, username: &str) -> ProfileResult<Option<Uuid>> {
        let Ok(username) = normalize_username(username) else {
            return Ok(None);
        };
        Ok(self
            .data()?
            .profiles
            .iter()
            .find(|p| p.username.as_deref() == Some(&username) && !self.is_deleting(p.id))
            .map(|p| p.id))
    }

    /// The value a signed session must carry to act for this account.
    pub fn account_credential(&self, id: Uuid) -> ProfileResult<Uuid> {
        let profile = self.profile(id)?;
        profile
            .username
            .and(profile.credential)
            .ok_or(ProfileError::NotFound)
    }

    /// Created by a new installation and never opened: it holds nothing to protect.
    fn is_pristine(&self, profile: &Profile) -> bool {
        profile.legacy_database.is_none()
            && profile.connect.is_none()
            && profile.never_protected
            && !profile.lock_enabled
            && !self.paths(profile).database.exists()
    }

    /// Profiles with data that predate user accounts.
    pub fn unclaimed_profiles(&self) -> ProfileResult<Vec<ProfileSummary>> {
        Ok(self
            .data()?
            .profiles
            .iter()
            .filter(|p| p.username.is_none() && !self.is_deleting(p.id) && !self.is_pristine(p))
            .map(ProfileSummary::from)
            .collect())
    }

    /// Returns the account and its one-time recovery code.
    pub fn register_account(
        &self,
        username: &str,
        name: &str,
        avatar: &str,
        password: &str,
    ) -> ProfileResult<(Uuid, String)> {
        let username = normalize_username(username)?;
        validate_name(name, avatar)?;
        validate_account_password(password)?;
        let (record, recovery) = new_lock_record(Some(password))?;
        let mut data = self.data()?;
        if data
            .profiles
            .iter()
            .any(|p| p.username.as_deref() == Some(&username))
        {
            return Err(ProfileError::UsernameTaken);
        }
        let mut next = data.clone();
        let adopted = next
            .profiles
            .iter()
            .position(|p| p.username.is_none() && !self.is_deleting(p.id) && self.is_pristine(p));
        let mut profile = match adopted {
            Some(index) => next.profiles.remove(index),
            None => Profile {
                id: Uuid::new_v4(),
                name: String::new(),
                avatar_id: String::new(),
                lock_enabled: true,
                never_protected: false,
                legacy_database: None,
                legacy_addons_root: None,
                connect: None,
                username: None,
                credential: None,
            },
        };
        profile.name = name.trim().into();
        profile.avatar_id = avatar.into();
        profile.lock_enabled = true;
        profile.never_protected = false;
        profile.username = Some(username);
        profile.credential = Some(Uuid::new_v4());
        let id = profile.id;
        next.default_profile_id.get_or_insert(id);
        // Do not publish the account until its password is saved.
        self.write_lock(&profile, &record)?;
        next.profiles.push(profile);
        self.save(&mut data, next)?;
        Ok((id, recovery.unwrap_or_default()))
    }

    /// Turns an existing profile into an account, keeping all its data. The host
    /// checks the server password first; `proof` is the profile's own password.
    pub fn claim_account(
        &self,
        id: Uuid,
        proof: Option<&str>,
        username: &str,
        name: &str,
        avatar: &str,
        password: &str,
    ) -> ProfileResult<String> {
        let username = normalize_username(username)?;
        validate_name(name, avatar)?;
        validate_account_password(password)?;
        if self.profile(id)?.username.is_some() {
            return Err(ProfileError::NotFound);
        }
        if self
            .data()?
            .profiles
            .iter()
            .any(|p| p.username.as_deref() == Some(&username))
        {
            return Err(ProfileError::UsernameTaken);
        }
        let recovery = self.set_password(id, proof, Some(password))?;
        let mut data = self.data()?;
        let mut next = data.clone();
        let profile = next
            .profiles
            .iter_mut()
            .find(|p| p.id == id && p.username.is_none() && !self.is_deleting(id))
            .ok_or(ProfileError::NotFound)?;
        profile.name = name.trim().into();
        profile.avatar_id = avatar.into();
        profile.username = Some(username);
        profile.credential = Some(Uuid::new_v4());
        self.save(&mut data, next)?;
        Ok(recovery.unwrap_or_default())
    }

    pub fn change_account_password(
        &self,
        id: Uuid,
        proof: &str,
        password: &str,
    ) -> ProfileResult<String> {
        validate_account_password(password)?;
        self.account_credential(id)?;
        Ok(self
            .set_password(id, Some(proof), Some(password))?
            .unwrap_or_default())
    }

    /// Spends the time of a real check, so a sign-in attempt does not reveal
    /// through its duration whether the username exists.
    pub fn reject_unknown_account(&self, proof: &str) -> ProfileError {
        let proof: String = proof.chars().take(128).collect();
        let _ = new_lock_record(Some(&format!("{proof:-<8}")));
        ProfileError::IncorrectPassword
    }

    pub(super) fn photo_path(&self, profile: &Profile) -> PathBuf {
        self.paths(profile).root.join("profile-photo")
    }

    /// The photo as a `data:` URL.
    pub fn photo(&self, id: Uuid) -> ProfileResult<Option<String>> {
        use base64::Engine as _;
        let bytes = match std::fs::read(self.photo_path(&self.profile(id)?)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(storage_io_error(error)),
        };
        Ok(photo_media_type(&bytes).map(|media_type| {
            format!(
                "data:{media_type};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            )
        }))
    }

    pub fn set_photo(&self, id: Uuid, bytes: Option<&[u8]>) -> ProfileResult<()> {
        let path = self.photo_path(&self.profile(id)?);
        let Some(bytes) = bytes else {
            return remove_owned_path(&path);
        };
        if bytes.len() > PROFILE_PHOTO_MAX_BYTES || photo_media_type(bytes).is_none() {
            return Err(ProfileError::Invalid(
                "Choose a smaller PNG, JPEG or WebP picture.".into(),
            ));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(storage_error)?;
        }
        atomic_write(&path, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Secrets(Mutex<HashMap<String, String>>);
    impl SecretStore for Secrets {
        fn list_secrets(&self) -> crate::Result<Vec<String>> {
            Ok(self.0.lock().unwrap().keys().cloned().collect())
        }
        fn get_secret(&self, key: &str) -> crate::Result<Option<String>> {
            Ok(self.0.lock().unwrap().get(key).cloned())
        }
        fn set_secret(&self, key: &str, value: &str) -> crate::Result<()> {
            self.0.lock().unwrap().insert(key.into(), value.into());
            Ok(())
        }
        fn delete_secret(&self, key: &str) -> crate::Result<()> {
            self.0.lock().unwrap().remove(key);
            Ok(())
        }
    }

    fn open(root: &std::path::Path) -> ProfileRegistry {
        ProfileRegistry::open(
            root.into(),
            root.join("app.db"),
            Arc::new(Secrets::default()),
        )
        .unwrap()
    }

    #[test]
    fn first_registration_adopts_the_empty_profile_and_the_next_one_is_separate() {
        let root = tempfile::tempdir().unwrap();
        let registry = open(root.path());
        assert!(registry.unclaimed_profiles().unwrap().is_empty());
        let (first, _) = registry
            .register_account(" Ruben ", "Ruben", DEFAULT_PROFILE_AVATAR, "password-one")
            .unwrap();
        assert_eq!(registry.default_id().unwrap(), first);
        assert_eq!(registry.account_id("RUBEN").unwrap(), Some(first));
        assert!(matches!(
            registry.register_account("ruben", "Other", DEFAULT_PROFILE_AVATAR, "password-two"),
            Err(ProfileError::UsernameTaken)
        ));
        let (second, _) = registry
            .register_account("alex", "Alex", DEFAULT_PROFILE_AVATAR, "password-two")
            .unwrap();
        assert_ne!(first, second);
        assert!(registry.verify(first, Some("password-two")).is_err());
        assert!(registry.verify(second, Some("password-two")).unwrap());
    }

    #[test]
    fn existing_data_is_claimed_and_never_given_to_a_registration() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("app.db"), b"existing").unwrap();
        let registry = open(root.path());
        let existing = registry.default_id().unwrap();
        assert_eq!(registry.unclaimed_profiles().unwrap()[0].id, existing);
        let (other, _) = registry
            .register_account("alex", "Alex", DEFAULT_PROFILE_AVATAR, "password-two")
            .unwrap();
        assert_ne!(other, existing);
        registry
            .claim_account(
                existing,
                None,
                "ruben",
                "Ruben",
                DEFAULT_PROFILE_AVATAR,
                "password-one",
            )
            .unwrap();
        assert!(registry.unclaimed_profiles().unwrap().is_empty());
        assert_eq!(registry.account_id("ruben").unwrap(), Some(existing));
        assert!(registry
            .claim_account(
                existing,
                Some("password-one"),
                "eve",
                "Eve",
                DEFAULT_PROFILE_AVATAR,
                "password-eve"
            )
            .is_err());
        assert_eq!(
            std::fs::read(root.path().join("app.db")).unwrap(),
            b"existing"
        );
    }

    #[test]
    fn claiming_a_locked_profile_needs_its_password() {
        let root = tempfile::tempdir().unwrap();
        let registry = open(root.path());
        let (profile, _) = registry
            .create_with_password("Alex", DEFAULT_PROFILE_AVATAR, Some("1234"))
            .unwrap();
        let claim = |proof| {
            registry.claim_account(
                profile.id,
                proof,
                "alex",
                "Alex",
                DEFAULT_PROFILE_AVATAR,
                "password-two",
            )
        };
        assert!(claim(None).is_err());
        assert!(claim(Some("4321")).is_err());
        claim(Some("1234")).unwrap();
    }

    #[test]
    fn changing_or_recovering_the_password_rotates_the_session_credential() {
        let root = tempfile::tempdir().unwrap();
        let registry = open(root.path());
        let (id, code) = registry
            .register_account("ruben", "Ruben", DEFAULT_PROFILE_AVATAR, "password-one")
            .unwrap();
        let first = registry.account_credential(id).unwrap();
        assert!(registry
            .change_account_password(id, "wrong", "password-two")
            .is_err());
        assert!(registry
            .change_account_password(id, "password-one", "short")
            .is_err());
        assert_eq!(registry.account_credential(id).unwrap(), first);
        registry
            .change_account_password(id, &code, "password-two")
            .unwrap();
        assert_ne!(registry.account_credential(id).unwrap(), first);
        assert!(
            registry.verify(id, Some(&code)).is_err(),
            "codes are single use"
        );
    }

    #[test]
    fn usernames_and_photos_are_restricted() {
        for name in ["ab", "a b c", "../etc", "élodie", &"a".repeat(33)] {
            assert!(normalize_username(name).is_err(), "{name}");
        }
        let root = tempfile::tempdir().unwrap();
        let registry = open(root.path());
        let (id, _) = registry
            .register_account("ruben", "Ruben", DEFAULT_PROFILE_AVATAR, "password-one")
            .unwrap();
        assert!(registry
            .set_photo(id, Some(b"<svg onload=alert(1)>"))
            .is_err());
        assert!(registry
            .set_photo(
                id,
                Some(&[&[0xff, 0xd8, 0xff][..], &vec![0; PROFILE_PHOTO_MAX_BYTES]].concat())
            )
            .is_err());
        registry
            .set_photo(id, Some(&[0xff, 0xd8, 0xff, 0]))
            .unwrap();
        assert!(registry
            .photo(id)
            .unwrap()
            .unwrap()
            .starts_with("data:image/jpeg;base64,"));
        registry.set_photo(id, None).unwrap();
        assert!(registry.photo(id).unwrap().is_none());
    }
}
