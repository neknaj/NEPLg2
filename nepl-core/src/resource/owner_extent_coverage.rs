use super::initialized_alias::RawCellAddressAliases;
use super::model::{OwnerStorageExtent, Place};
use super::owner_extent::OwnerExtentProof;
use super::owner_extent_coverage_place::{prove_scalar_place_covers, prove_scaled_place_covers};

/// アドレスのオフセットを含む必要量と、確保済みの領域の大きさを比較する。
/// 符号や積を確定できない場合は、診断に推定値を含めない。
pub(super) fn known_extent_mismatch(
    raw_aliases: &RawCellAddressAliases,
    extent: &OwnerStorageExtent,
    required: &Place,
) -> Option<super::report::OwnerExtentMismatch> {
    let required_bytes = u64::try_from(raw_aliases.i32_value(required)?).ok()?;
    known_byte_extent_mismatch(raw_aliases, extent, required_bytes)
}

pub(super) fn known_byte_extent_mismatch(
    raw_aliases: &RawCellAddressAliases,
    extent: &OwnerStorageExtent,
    required_bytes: u64,
) -> Option<super::report::OwnerExtentMismatch> {
    let (source, scale) = match extent {
        OwnerStorageExtent::PayloadBytes { bytes } => (bytes, 1),
        OwnerStorageExtent::PayloadBytesScaled { source, scale } => (source, *scale),
        OwnerStorageExtent::Unknown | OwnerStorageExtent::RegionTokenSize => return None,
    };
    let count = u64::try_from(raw_aliases.i32_value(source)?).ok()?;
    let available_bytes = count.checked_mul(u64::try_from(scale).ok()?)?;
    (required_bytes > available_bytes).then_some(super::report::OwnerExtentMismatch {
        required_bytes,
        available_bytes,
    })
}

pub(super) fn prove_owner_extent_covers_argument(
    raw_aliases: &RawCellAddressAliases,
    extent: &OwnerStorageExtent,
    required: &Place,
) -> OwnerExtentProof {
    match extent {
        OwnerStorageExtent::Unknown | OwnerStorageExtent::RegionTokenSize => {
            OwnerExtentProof::Unknown
        }
        OwnerStorageExtent::PayloadBytes { bytes } => {
            prove_scalar_place_covers(raw_aliases, bytes, required)
        }
        OwnerStorageExtent::PayloadBytesScaled { source, scale } => {
            prove_scaled_place_covers(raw_aliases, source, *scale, required)
        }
    }
}
