//! Hardware mute of the default input device through CoreAudio.
//!
//! The mute is the device's own `kAudioDevicePropertyMute` on the input
//! scope, the switch an app like Audio MIDI Setup flips. It is deliberately
//! not the input volume: setting the volume to zero still leaves the device
//! open and loses the level the user picked. A device that exposes no
//! settable mute is left alone and logged, never turned down instead.
//!
//! Some devices put the mute on the main element, others only on each
//! channel; every settable element found is written so a stereo microphone
//! does not end up half muted.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;

use openlogi_core::binding::MicrophoneMute;

type ObjectId = u32;
type Selector = u32;
type Scope = u32;
type Element = u32;
type OsStatus = i32;

#[repr(C)]
struct PropertyAddress {
    selector: Selector,
    scope: Scope,
    element: Element,
}

// CoreAudio constants are four-character codes from AudioHardwareBase.h.
const SYSTEM_OBJECT: ObjectId = 1;
const UNKNOWN_OBJECT: ObjectId = 0;
const SCOPE_GLOBAL: Scope = u32::from_be_bytes(*b"glob");
const SCOPE_INPUT: Scope = u32::from_be_bytes(*b"inpt");
const ELEMENT_MAIN: Element = 0;
const DEFAULT_INPUT_DEVICE: Selector = u32::from_be_bytes(*b"dIn ");
const DEVICE_MUTE: Selector = u32::from_be_bytes(*b"mute");
const STREAM_CONFIGURATION: Selector = u32::from_be_bytes(*b"slay");

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectHasProperty(object_id: ObjectId, address: *const PropertyAddress) -> u8;

    fn AudioObjectIsPropertySettable(
        object_id: ObjectId,
        address: *const PropertyAddress,
        settable: *mut u8,
    ) -> OsStatus;

    fn AudioObjectGetPropertyDataSize(
        object_id: ObjectId,
        address: *const PropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const c_void,
        data_size: *mut u32,
    ) -> OsStatus;

    fn AudioObjectGetPropertyData(
        object_id: ObjectId,
        address: *const PropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const c_void,
        data_size: *mut u32,
        data: *mut c_void,
    ) -> OsStatus;

    fn AudioObjectSetPropertyData(
        object_id: ObjectId,
        address: *const PropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const c_void,
        data_size: u32,
        data: *const c_void,
    ) -> OsStatus;
}

/// Why the default input device could not be muted or unmuted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MicrophoneError {
    /// No input device is selected in Sound settings.
    NoInputDevice,
    /// The device offers no mute switch the host may set.
    MuteUnsupported,
    /// CoreAudio rejected a call with this `OSStatus`.
    CoreAudio(OsStatus),
}

/// Apply `request` to the default input device.
pub(super) fn apply(request: MicrophoneMute) {
    match set(request) {
        Ok(muted) => tracing::info!(muted, "microphone mute applied"),
        Err(error) => tracing::warn!(?error, ?request, "microphone mute not applied"),
    }
}

/// Apply `request` and return whether the microphone is muted afterwards.
pub(crate) fn set(request: MicrophoneMute) -> Result<bool, MicrophoneError> {
    let device = default_input_device()?;
    let elements = mute_elements(device);
    let Some(&first) = elements.first() else {
        return Err(MicrophoneError::MuteUnsupported);
    };
    let muted = match request {
        MicrophoneMute::Mute => true,
        MicrophoneMute::Unmute => false,
        MicrophoneMute::Toggle => !read_mute(device, first)?,
    };
    for element in elements {
        write_mute(device, element, muted)?;
    }
    Ok(muted)
}

/// Whether the default input device is muted, or why that cannot be read.
#[cfg(test)]
fn is_muted() -> Result<bool, MicrophoneError> {
    let device = default_input_device()?;
    let first = *mute_elements(device)
        .first()
        .ok_or(MicrophoneError::MuteUnsupported)?;
    read_mute(device, first)
}

fn default_input_device() -> Result<ObjectId, MicrophoneError> {
    let address = PropertyAddress {
        selector: DEFAULT_INPUT_DEVICE,
        scope: SCOPE_GLOBAL,
        element: ELEMENT_MAIN,
    };
    let mut device: ObjectId = UNKNOWN_OBJECT;
    let mut size = u32_size::<ObjectId>();
    // SAFETY: the address is a valid system-object property and `device` is a
    // writable AudioObjectID whose byte size is passed in `size`.
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM_OBJECT,
            &raw const address,
            0,
            ptr::null(),
            &raw mut size,
            (&raw mut device).cast(),
        )
    };
    if status != 0 {
        return Err(MicrophoneError::CoreAudio(status));
    }
    if device == UNKNOWN_OBJECT {
        return Err(MicrophoneError::NoInputDevice);
    }
    Ok(device)
}

/// The input-scope elements that carry a settable mute: the main element
/// when it has one, otherwise each input channel that does.
fn mute_elements(device: ObjectId) -> Vec<Element> {
    if is_settable_mute(device, ELEMENT_MAIN) {
        return vec![ELEMENT_MAIN];
    }
    (1..=input_channel_count(device))
        .filter(|&channel| is_settable_mute(device, channel))
        .collect()
}

fn is_settable_mute(device: ObjectId, element: Element) -> bool {
    let address = mute_address(element);
    // SAFETY: `address` is a valid property address for a live device id.
    if unsafe { AudioObjectHasProperty(device, &raw const address) } == 0 {
        return false;
    }
    let mut settable = 0u8;
    // SAFETY: as above, and `settable` is a writable Boolean.
    let status =
        unsafe { AudioObjectIsPropertySettable(device, &raw const address, &raw mut settable) };
    status == 0 && settable != 0
}

/// Input channels across all of the device's input streams, from its
/// `AudioBufferList` stream configuration. Zero when it cannot be read.
fn input_channel_count(device: ObjectId) -> u32 {
    let address = PropertyAddress {
        selector: STREAM_CONFIGURATION,
        scope: SCOPE_INPUT,
        element: ELEMENT_MAIN,
    };
    let mut size = 0u32;
    // SAFETY: valid address for a live device id; `size` is writable.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(device, &raw const address, 0, ptr::null(), &raw mut size)
    };
    let Ok(byte_len) = usize::try_from(size) else {
        return 0;
    };
    if status != 0 || byte_len < size_of::<u32>() {
        return 0;
    }
    // An AudioBufferList is a UInt32 count followed by that many
    // AudioBuffers { UInt32 channels; UInt32 byteSize; void *data }. Read it
    // into u64 words so the buffer is aligned for the pointer field.
    let mut words = vec![0u64; byte_len.div_ceil(size_of::<u64>())];
    // SAFETY: `words` holds at least `size` bytes, as the size query reported.
    let status = unsafe {
        AudioObjectGetPropertyData(
            device,
            &raw const address,
            0,
            ptr::null(),
            &raw mut size,
            words.as_mut_ptr().cast(),
        )
    };
    if status != 0 {
        return 0;
    }
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_ne_bytes()).collect();
    buffer_list_channels(&bytes[..byte_len.min(bytes.len())])
}

/// Sum the channel counts of a raw `AudioBufferList`.
fn buffer_list_channels(bytes: &[u8]) -> u32 {
    // AudioBuffer: mNumberChannels (u32), mDataByteSize (u32), mData (ptr).
    let buffer_size = 2 * size_of::<u32>() + size_of::<*mut c_void>();
    // The buffers start at pointer alignment after the u32 count.
    let first_buffer = size_of::<*mut c_void>();
    let read_u32 = |offset: usize| {
        bytes
            .get(offset..offset + size_of::<u32>())
            .and_then(|slice| <[u8; 4]>::try_from(slice).ok())
            .map(u32::from_ne_bytes)
    };
    let Some(count) = read_u32(0) else {
        return 0;
    };
    (0..count)
        .filter_map(|index| {
            let index = usize::try_from(index).ok()?;
            read_u32(first_buffer + index * buffer_size)
        })
        .fold(0u32, u32::saturating_add)
}

fn read_mute(device: ObjectId, element: Element) -> Result<bool, MicrophoneError> {
    let address = mute_address(element);
    let mut value = 0u32;
    let mut size = u32_size::<u32>();
    // SAFETY: valid address for a live device id; `value` is a writable UInt32.
    let status = unsafe {
        AudioObjectGetPropertyData(
            device,
            &raw const address,
            0,
            ptr::null(),
            &raw mut size,
            (&raw mut value).cast(),
        )
    };
    if status != 0 {
        return Err(MicrophoneError::CoreAudio(status));
    }
    Ok(value != 0)
}

fn write_mute(device: ObjectId, element: Element, muted: bool) -> Result<(), MicrophoneError> {
    let address = mute_address(element);
    let value = u32::from(muted);
    // SAFETY: valid address for a live device id; `value` is a readable UInt32.
    let status = unsafe {
        AudioObjectSetPropertyData(
            device,
            &raw const address,
            0,
            ptr::null(),
            u32_size::<u32>(),
            (&raw const value).cast(),
        )
    };
    if status != 0 {
        return Err(MicrophoneError::CoreAudio(status));
    }
    Ok(())
}

fn mute_address(element: Element) -> PropertyAddress {
    PropertyAddress {
        selector: DEVICE_MUTE,
        scope: SCOPE_INPUT,
        element,
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "only used for u32-sized CoreAudio scalars"
)]
const fn u32_size<T>() -> u32 {
    size_of::<T>() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_list_channels_sums_every_buffer() {
        let pointer = size_of::<*mut c_void>();
        let buffer = 8 + pointer;
        let mut bytes = vec![0u8; pointer + 2 * buffer];
        bytes[..4].copy_from_slice(&2u32.to_ne_bytes());
        bytes[pointer..pointer + 4].copy_from_slice(&1u32.to_ne_bytes());
        bytes[pointer + buffer..pointer + buffer + 4].copy_from_slice(&2u32.to_ne_bytes());
        assert_eq!(buffer_list_channels(&bytes), 3);
    }

    #[test]
    fn buffer_list_channels_ignores_a_truncated_list() {
        let mut bytes = vec![0u8; 4];
        bytes.copy_from_slice(&5u32.to_ne_bytes());
        assert_eq!(buffer_list_channels(&bytes), 0);
    }

    /// Reads the real default input device; changes nothing.
    /// `cargo test -p openlogi-inject microphone_mute_state_is_readable -- --ignored --nocapture`
    #[test]
    #[ignore = "reads this Mac's audio hardware"]
    fn microphone_mute_state_is_readable() {
        let device = default_input_device();
        println!("default input device: {device:?}");
        if let Ok(device) = device {
            println!("settable mute elements: {:?}", mute_elements(device));
            println!("input channels: {}", input_channel_count(device));
        }
        println!("muted: {:?}", is_muted());
    }

    /// Mutes, checks, and restores the real default input device.
    /// `cargo test -p openlogi-inject microphone_mute_round_trip -- --ignored --nocapture`
    #[test]
    #[ignore = "briefly mutes this Mac's microphone"]
    fn microphone_mute_round_trip() {
        let before = is_muted().expect("mute must be readable");
        assert_eq!(set(MicrophoneMute::Toggle), Ok(!before));
        assert_eq!(is_muted(), Ok(!before));
        assert_eq!(set(MicrophoneMute::Toggle), Ok(before));
        assert_eq!(is_muted(), Ok(before));
        assert_eq!(set(MicrophoneMute::Mute), Ok(true));
        assert_eq!(set(MicrophoneMute::Unmute), Ok(false));
        let restore = if before {
            MicrophoneMute::Mute
        } else {
            MicrophoneMute::Unmute
        };
        assert_eq!(set(restore), Ok(before));
    }
}
