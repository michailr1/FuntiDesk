//! Only accept the reviewed Amyuni archive. Never unpack its installer programs.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Cursor, Read},
    path::Path,
};

const SHA256: &str = "629b51e9944762bae73948171c65d09a79595cf4c771a82ebc003fbba5b24f51";
const FILES: [&str; 4] = [
    "License.txt",
    "usbmmIdd.inf",
    "usbmmidd.cat",
    "x64/usbmmIdd.dll",
];

pub fn verified(bytes: &[u8]) -> bool {
    format!("{:x}", Sha256::digest(bytes)) == SHA256
}

pub fn extract(bytes: &[u8], root: &Path) -> io::Result<()> {
    if !verified(bytes) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Amyuni SHA-256"));
    }
    extract_files(bytes, root)
}

fn extract_files(bytes: &[u8], root: &Path) -> io::Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    fs::create_dir(root.join("x64"))?;
    for name in FILES {
        let mut file = zip.by_name(&format!("usbmmidd_v2/{name}"))?;
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        fs::write(root.join(name), data)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn rejects_unverified_bytes_before_writing_and_only_extracts_driver_files() {
        let dir = std::env::temp_dir().join(format!("funti-driver-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for name in FILES
            .into_iter()
            .chain(["deviceinstaller64.exe", "usbmmidd.bat", "../outside"])
        {
            archive
                .start_file(
                    format!("usbmmidd_v2/{name}"),
                    zip::write::FileOptions::default(),
                )
                .unwrap();
            archive.write_all(name.as_bytes()).unwrap();
        }
        let bytes = archive.finish().unwrap().into_inner();
        assert!(extract(&bytes, &dir).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        extract_files(&bytes, &dir).unwrap();
        for name in FILES {
            assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), name);
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
        fs::remove_dir_all(dir).unwrap();
    }
}
