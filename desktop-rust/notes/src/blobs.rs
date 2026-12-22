//! The encrypted blobs in which AI records and grammar lessons travel through the notes server.
//! Other computers and the phone read and write the same blobs, so every format here is fixed.
//! The cryptography is Windows' own (CNG).

use std::io;

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use serde_json::{json, Value};
use zeroize::Zeroizing;

pub type Key = Zeroizing<[u8; 32]>;

/// A blob's plaintext stays under the server's 160000-byte ciphertext limit (the tag adds 16 bytes).
pub const SLICE: usize = 148_000;
const NONCE: usize = 12;
const TAG: usize = 16;

#[cfg(windows)]
mod cng {
    use std::io;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Security::Cryptography::*;

    use super::{NONCE, TAG};

    /// SHA-256, or HMAC-SHA-256 with a key.
    pub fn digest(key: Option<&[u8]>, data: &[u8]) -> [u8; 32] {
        let algorithm = match key {
            Some(_) => BCRYPT_HMAC_SHA256_ALG_HANDLE,
            None => BCRYPT_SHA256_ALG_HANDLE,
        };
        let mut hash = [0; 32];
        let status = unsafe {
            BCryptHash(
                algorithm,
                key.map_or(null(), <[u8]>::as_ptr),
                key.map_or(0, <[u8]>::len) as u32,
                data.as_ptr(),
                data.len() as u32,
                hash.as_mut_ptr(),
                hash.len() as u32,
            )
        };
        assert_eq!(status, 0, "Windows has no SHA-256");
        hash
    }

    /// AES-256-GCM. Encrypting fills in the tag, decrypting checks it.
    pub fn gcm(
        encrypt: bool,
        key: &[u8; 32],
        nonce: &[u8; NONCE],
        bound: &[u8],
        tag: &mut [u8; TAG],
        input: &[u8],
    ) -> io::Result<Vec<u8>> {
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_ptr().cast_mut(),
            cbNonce: NONCE as u32,
            pbAuthData: bound.as_ptr().cast_mut(),
            cbAuthData: bound.len() as u32,
            pbTag: tag.as_mut_ptr(),
            cbTag: TAG as u32,
            ..Default::default()
        };
        let mut output = vec![0; input.len()];
        let mut written = 0;
        // The key is copied into the handle, which is released on every path.
        let status = unsafe {
            let mut handle = null_mut();
            let mut status = BCryptGenerateSymmetricKey(
                BCRYPT_AES_GCM_ALG_HANDLE,
                &mut handle,
                null_mut(),
                0,
                key.as_ptr(),
                key.len() as u32,
                0,
            );
            if status == 0 {
                let run = if encrypt {
                    BCryptEncrypt
                } else {
                    BCryptDecrypt
                };
                status = run(
                    handle,
                    input.as_ptr(),
                    input.len() as u32,
                    (&raw const info).cast(),
                    null_mut(),
                    0,
                    output.as_mut_ptr(),
                    output.len() as u32,
                    &mut written,
                    0,
                );
                BCryptDestroyKey(handle);
            }
            status
        };
        if status != 0 || written as usize != output.len() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(output)
    }
}

#[cfg(not(windows))]
mod cng {
    use std::io;

    pub fn digest(_: Option<&[u8]>, _: &[u8]) -> [u8; 32] {
        unimplemented!("AI records need Windows")
    }

    pub fn gcm(
        _: bool,
        _: &[u8; 32],
        _: &[u8; 12],
        _: &[u8],
        _: &mut [u8; 16],
        _: &[u8],
    ) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn sha256(data: &[u8]) -> String {
    hex(&cng::digest(None, data))
}

fn uuid(bytes: &[u8]) -> String {
    let mut id: [u8; 16] = bytes[..16].try_into().unwrap();
    id[6] = (id[6] & 0x0f) | 0x40;
    id[8] = (id[8] & 0x3f) | 0x80;
    let id = hex(&id);
    let parts = [&id[..8], &id[8..12], &id[12..16], &id[16..20], &id[20..]];
    parts.join("-")
}

/// Ids come from the vault key, so the server cannot tell which session a blob belongs to.
pub fn session_id(key: &Key, session: &str, part: usize) -> String {
    let label = format!("tnotes-ai-v1:blob:{session}:{part}");
    uuid(&cng::digest(Some(&key[..]), label.as_bytes()))
}

/// The first block of AES-GCM's key stream for a nonce made from the label. That nonce encrypts nothing
/// else, and the phone can work the id out with its key, which it may use but never read.
pub fn grammar_id(key: &Key, month: &str, part: usize) -> String {
    let label = format!("tnotes-grammar-v1:grammar:{month}:{part}");
    let nonce = cng::digest(None, label.as_bytes());
    let nonce = nonce[..NONCE].try_into().unwrap();
    let block = cng::gcm(true, key, nonce, &[], &mut [0; TAG], &[0; 16]);
    uuid(&block.expect("Windows has no AES-GCM"))
}

// Binds a blob to its vault and id. The notes records use 'tnotes-v1:', so one never passes for the other.
fn bound(vault: &str, id: &str) -> Vec<u8> {
    format!("tnotes-ai-v1:{vault}:{id}").into_bytes()
}

/// AES-256-GCM laid out as Web Crypto does: the ciphertext, then the tag.
pub fn seal(key: &Key, vault: &str, id: &str, plain: &[u8]) -> io::Result<Value> {
    let mut nonce = [0; NONCE];
    getrandom::fill(&mut nonce).map_err(|_| io::Error::other("No random numbers"))?;
    let mut tag = [0; TAG];
    let mut data = cng::gcm(true, key, &nonce, &bound(vault, id), &mut tag, plain)?;
    data.extend(tag);
    Ok(json!({"iv": STANDARD.encode(nonce), "data": STANDARD.encode(data)}))
}

pub fn unseal(key: &Key, vault: &str, id: &str, envelope: &Value) -> Option<Vec<u8>> {
    let bytes = |name: &str| STANDARD.decode(envelope[name].as_str()?).ok();
    let nonce = bytes("iv")?.try_into().ok()?;
    let data = bytes("data")?;
    let (data, tag) = data.split_last_chunk::<TAG>()?;
    cng::gcm(
        false,
        key,
        &nonce,
        &bound(vault, id),
        &mut tag.clone(),
        data,
    )
    .ok()
}

/// Plaintext: 4-byte header length, header JSON, then this part's slice of the gzip file.
pub fn pack(header: &impl Serialize, slice: &[u8]) -> io::Result<Vec<u8>> {
    let header = serde_json::to_vec(header)?;
    let size = (header.len() as u32).to_be_bytes();
    Ok([&size[..], &header, slice].concat())
}

pub fn unpack(plain: &[u8]) -> Option<(Value, &[u8])> {
    let (size, rest) = plain.split_first_chunk::<4>()?;
    let size = u32::from_be_bytes(*size) as usize;
    if !(2..=4096).contains(&size) {
        return None;
    }
    let (header, slice) = rest.split_at_checked(size)?;
    Some((serde_json::from_slice(header).ok()?, slice))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made by the original ai-sync.cjs and grammar.cjs with the key 00 01 02 … 1f.
    #[test]
    fn formats_match_the_other_computers() {
        let key = Key::new(std::array::from_fn(|i| i as u8));
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            session_id(&key, "codex-0001", 2),
            "35b99ca0-5559-4f37-8c19-8afa320c0564"
        );
        assert_eq!(
            grammar_id(&key, "2026-11", 0),
            "e00cf58a-5053-4057-afcb-1ac02d832c30"
        );
        let envelope = json!({"iv": "Kk2/et045DOIVQmr", "data": "JizSUmbwYFj3IgYYMX1RnWJBNfq8FoRr0PtSK4gnAwhjfjrtDFoGuZaR78XH9vBjbaCrnhlSHy8="});
        let plain = unseal(&key, "vault", "id-1", &envelope).unwrap();
        let (header, slice) = unpack(&plain).unwrap();
        assert_eq!(header, json!({"format": 1, "session": "测试"}));
        assert_eq!(slice, b"slice");
    }

    #[test]
    fn a_blob_opens_only_where_it_belongs() {
        let key = Key::new([7; 32]);
        let plain = pack(&json!({"parts": 0}), b"").unwrap();
        let sealed = seal(&key, "vault", "id-1", &plain).unwrap();
        assert_eq!(unseal(&key, "vault", "id-1", &sealed), Some(plain));
        assert_eq!(unseal(&key, "vault", "id-2", &sealed), None);
        assert_eq!(unseal(&key, "other", "id-1", &sealed), None);
        assert_eq!(unseal(&Key::new([8; 32]), "vault", "id-1", &sealed), None);
        assert_eq!(
            unseal(&key, "vault", "id-1", &json!({"iv": "AAAA", "data": ""})),
            None
        );
        for damaged in [&b""[..], &[0, 0, 0, 9, b'{'], &[0xff; 8]] {
            assert!(unpack(damaged).is_none());
        }
    }
}
