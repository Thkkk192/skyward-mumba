use crate::tools;
use anyhow::Result;
use std::path::Path;

const BOX: &str = "toybox";
const BLKID: &str = "blkid";

const DUMP_EROFS: &str = "dump.erofs";
const EROFS: &str = "erofs";

pub fn filesystem(device: &Path) -> Result<Option<String>> {
    let path = tools::path(device)?;
    let ran = tools::find(BOX)?.run(&[BLKID.to_string(), path.clone()])?;
    if let Some(named) = named(&ran.said) {
        return Ok(Some(named));
    }
    let erofs = tools::find(DUMP_EROFS)?.run(&[path])?;
    Ok((erofs.status == 0).then(|| EROFS.to_string()))
}

fn named(said: &str) -> Option<String> {
    said.split_whitespace().find_map(|field| {
        let value = field.strip_prefix("TYPE=")?.trim_matches('"');
        (!value.is_empty()).then(|| value.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filesystem_is_read_off_the_line_blkid_prints() {
        assert_eq!(
            named("/dev/block/dm-8: TYPE=\"f2fs\"\n").as_deref(),
            Some("f2fs")
        );
        assert_eq!(
            named("/dev/block/dm-9: LABEL=\"metadata\" UUID=\"2d0f\" TYPE=\"ext4\"").as_deref(),
            Some("ext4")
        );
    }

    #[test]
    fn a_partition_blkid_makes_nothing_of_holds_no_filesystem_it_knows() {
        assert_eq!(named(""), None, "a partition it says nothing about");
        assert_eq!(
            named("/dev/block/dm-8: PTTYPE=\"dos\""),
            None,
            "a partition table is not a filesystem"
        );
    }
}
