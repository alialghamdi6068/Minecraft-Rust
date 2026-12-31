//! Batch-oriented native routines intended for a Fabric-side renderer bridge.
//!
//! Input layout: exactly 16*16*16 bytes, indexed as (y * 16 + z) * 16 + x.
//! A non-zero byte means the voxel is fully opaque. Output contains one bitmask
//! per voxel: +X, -X, +Y, -Y, +Z, -Z. Bits are set when a face borders an empty
//! voxel or the edge of this section. Section-edge faces are intentionally kept;
//! the adjacent section must resolve cross-section visibility.

const EDGE: usize = 16;
const VOLUME: usize = EDGE * EDGE * EDGE;
const POS_X: u8 = 1 << 0;
const NEG_X: u8 = 1 << 1;
const POS_Y: u8 = 1 << 2;
const NEG_Y: u8 = 1 << 3;
const POS_Z: u8 = 1 << 4;
const NEG_Z: u8 = 1 << 5;

/// Computes visible boundary faces for a 16³ opaque-voxel snapshot.
pub fn visible_face_masks(opaque: &[u8]) -> Result<Vec<u8>, &'static str> {
    if opaque.len() != VOLUME {
        return Err("voxel snapshot must contain exactly 4096 bytes");
    }

    let mut output = vec![0_u8; VOLUME];
    for y in 0..EDGE {
        for z in 0..EDGE {
            for x in 0..EDGE {
                let current = index(x, y, z);
                if opaque[current] == 0 {
                    continue;
                }

                let mut mask = 0_u8;
                if x + 1 == EDGE || opaque[index(x + 1, y, z)] == 0 {
                    mask |= POS_X;
                }
                if x == 0 || opaque[index(x - 1, y, z)] == 0 {
                    mask |= NEG_X;
                }
                if y + 1 == EDGE || opaque[index(x, y + 1, z)] == 0 {
                    mask |= POS_Y;
                }
                if y == 0 || opaque[index(x, y - 1, z)] == 0 {
                    mask |= NEG_Y;
                }
                if z + 1 == EDGE || opaque[index(x, y, z + 1)] == 0 {
                    mask |= POS_Z;
                }
                if z == 0 || opaque[index(x, y, z - 1)] == 0 {
                    mask |= NEG_Z;
                }
                output[current] = mask;
            }
        }
    }

    Ok(output)
}

#[inline]
const fn index(x: usize, y: usize, z: usize) -> usize {
    (y * EDGE + z) * EDGE + x
}

/// JNI entry point for dev.ali.mcrust.NativeBridge.visibleFaces(byte[]).
/// Returns null on malformed input or JNI errors.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_ali_mcrust_NativeBridge_visibleFaces(
    mut env: jni::JNIEnv,
    _class: jni::objects::JClass,
    input: jni::objects::JByteArray,
) -> jni::sys::jbyteArray {
    let bytes = match env.convert_byte_array(&input) {
        Ok(bytes) => bytes,
        Err(_) => return std::ptr::null_mut(),
    };

    let masks = match visible_face_masks(&bytes) {
        Ok(masks) => masks,
        Err(_) => return std::ptr::null_mut(),
    };

    let signed: Vec<i8> = masks.into_iter().map(|value| value as i8).collect();
    match env.byte_array_from_slice(&signed) {
        Ok(array) => array.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_wrong_snapshot_size() {
        assert!(visible_face_masks(&[]).is_err());
        assert!(visible_face_masks(&vec![0; VOLUME - 1]).is_err());
    }

    #[test]
    fn empty_section_has_no_faces() {
        let masks = visible_face_masks(&vec![0; VOLUME]).unwrap();
        assert!(masks.iter().all(|mask| *mask == 0));
    }

    #[test]
    fn isolated_voxel_exposes_all_six_faces() {
        let mut input = vec![0; VOLUME];
        input[index(8, 8, 8)] = 1;
        let output = visible_face_masks(&input).unwrap();
        assert_eq!(output[index(8, 8, 8)], 0b00_111111);
        assert_eq!(output.iter().filter(|mask| **mask != 0).count(), 1);
    }

    #[test]
    fn adjacent_opaque_voxels_hide_the_shared_face() {
        let mut input = vec![0; VOLUME];
        input[index(8, 8, 8)] = 1;
        input[index(9, 8, 8)] = 1;
        let output = visible_face_masks(&input).unwrap();
        assert_eq!(output[index(8, 8, 8)] & POS_X, 0);
        assert_eq!(output[index(9, 8, 8)] & NEG_X, 0);
        assert_ne!(output[index(8, 8, 8)] & NEG_X, 0);
        assert_ne!(output[index(9, 8, 8)] & POS_X, 0);
    }

    #[test]
    fn section_boundary_faces_are_preserved() {
        let mut input = vec![0; VOLUME];
        input[index(0, 0, 0)] = 1;
        let output = visible_face_masks(&input).unwrap();
        assert_eq!(
            output[index(0, 0, 0)],
            NEG_X | NEG_Y | NEG_Z | POS_X | POS_Y | POS_Z
        );
    }
}
