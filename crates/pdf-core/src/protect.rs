use crate::{CoreError, DocId, DocStore};
use lopdf::{
    encryption::crypt_filters::{Aes256CryptFilter, CryptFilter},
    Document, EncryptionState, EncryptionVersion, Object, Permissions,
};
use std::{collections::BTreeMap, sync::Arc};

impl DocStore {
    /// The current document as a new PDF locked with `password` (AES-256), or with no password at all if `None`.
    /// PDFium can't encrypt, so lopdf does it; the open document is left as it is.
    pub fn protect(&self, id: DocId, password: Option<&str>, allow_print: bool, allow_copy: bool) -> Result<Vec<u8>, CoreError> {
        let e = self.docs.get(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        if password == Some("") {
            return Err(CoreError::InvalidEdit("the password is empty".into()));
        }
        let bad = |e: lopdf::Error| CoreError::Corrupt(e.to_string());
        // lopdf decrypts on load (and drops /Encrypt): with the tab's password, or an empty one (owner-only files)
        let opts = lopdf::LoadOptions::with_password(e.password.as_deref().unwrap_or(""));
        let mut doc = Document::load_mem_with_options(&e.bytes, opts).map_err(bad)?;
        let Some(password) = password else {
            return save(&mut doc);
        };
        if doc.trailer.get(b"ID").is_err() {
            let id = Object::String(random(16)?, lopdf::StringFormat::Hexadecimal);
            doc.trailer.set("ID", vec![id.clone(), id]);
        }
        let mut permissions = Permissions::all();
        if !allow_print {
            permissions.remove(Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY);
        }
        if !allow_copy {
            permissions.remove(Permissions::COPYABLE);
        }
        // nobody needs the owner password: a random one keeps the permissions from being lifted with the user password
        let owner: String = random(16)?.iter().map(|b| format!("{b:02x}")).collect();
        let key = random(32)?;
        let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
        let state = EncryptionState::try_from(EncryptionVersion::V5 {
            encrypt_metadata: true,
            crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
            file_encryption_key: &key,
            stream_filter: b"StdCF".to_vec(),
            string_filter: b"StdCF".to_vec(),
            owner_password: &owner,
            user_password: password,
            permissions,
        })
        .map_err(|e| CoreError::InvalidEdit(e.to_string()))?;
        doc.encrypt(&state).map_err(bad)?;
        save(&mut doc)
    }
}

fn random(n: usize) -> Result<Vec<u8>, CoreError> {
    let mut v = vec![0; n];
    getrandom::fill(&mut v).map_err(|e| CoreError::Io(e.to_string()))?;
    Ok(v)
}

fn save(doc: &mut Document) -> Result<Vec<u8>, CoreError> {
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(|e| CoreError::Io(e.to_string()))?;
    Ok(out)
}
