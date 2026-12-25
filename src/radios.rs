//! `Windows.Devices.Radios`: what turns the Wi-Fi and the Bluetooth on and off. As the `windows`
//! crate writes it, but only what is used: its feature would compile all of Rune again.
use windows::Foundation::Collections::IVectorView;
use windows::Foundation::IAsyncOperation;
use windows_core::imp::{ConstBuffer, define_interface, factory, interface_hierarchy};
use windows_core::{CopyType, HRESULT, IInspectable, IInspectable_Vtbl, IUnknown, Interface, Result, RuntimeName, RuntimeType, Type, TypeKind};
use std::ffi::c_void;

macro_rules! number {
    ($name:ident, $signature:literal) => {
        #[repr(transparent)]
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct $name(pub i32);
        impl TypeKind for $name {
            type TypeKind = CopyType;
        }
        impl RuntimeType for $name {
            const SIGNATURE: ConstBuffer = ConstBuffer::from_slice($signature);
        }
    };
}
number!(Access, b"enum(Windows.Devices.Radios.RadioAccessStatus;i4)");
number!(Kind, b"enum(Windows.Devices.Radios.RadioKind;i4)");
number!(State, b"enum(Windows.Devices.Radios.RadioState;i4)");

const ALLOWED: Access = Access(1);
pub const WIFI: Kind = Kind(1);
pub const BLUETOOTH: Kind = Kind(3);
const ON: State = State(1);
const OFF: State = State(2);

define_interface!(IRadio, IRadio_Vtbl, 0x252118df_b33e_416a_875f_1cf38ae2d83e);
impl RuntimeType for IRadio {
    const SIGNATURE: ConstBuffer = ConstBuffer::for_interface::<Self>();
}
#[repr(C)]
pub struct IRadio_Vtbl {
    pub base__: IInspectable_Vtbl,
    set_state: unsafe extern "system" fn(*mut c_void, State, *mut *mut c_void) -> HRESULT,
    state_changed: usize,
    remove_state_changed: usize,
    state: unsafe extern "system" fn(*mut c_void, *mut State) -> HRESULT,
    name: usize,
    kind: unsafe extern "system" fn(*mut c_void, *mut Kind) -> HRESULT,
}

define_interface!(IRadioStatics, IRadioStatics_Vtbl, 0x5fb6a12e_67cb_46ae_aae9_65919f86eff4);
impl RuntimeType for IRadioStatics {
    const SIGNATURE: ConstBuffer = ConstBuffer::for_interface::<Self>();
}
#[repr(C)]
pub struct IRadioStatics_Vtbl {
    pub base__: IInspectable_Vtbl,
    radios: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    selector: usize,
    from_id: usize,
    request: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(transparent)]
#[derive(PartialEq, Eq, Debug, Clone)]
pub struct Radio(IUnknown);
interface_hierarchy!(Radio, IUnknown, IInspectable);
impl RuntimeType for Radio {
    const SIGNATURE: ConstBuffer = ConstBuffer::for_class::<Self, IRadio>();
}
unsafe impl Interface for Radio {
    type Vtable = IRadio_Vtbl;
    const IID: windows_core::GUID = <IRadio as Interface>::IID;
}
impl RuntimeName for Radio {
    const NAME: &'static str = "Windows.Devices.Radios.Radio";
}

/// Asked again each time, not kept as the crate does: it is gone when the last thread that uses COM
/// ends, and who had kept it would crash
fn statics<R>(f: impl FnOnce(&IRadioStatics) -> Result<R>) -> Result<R> {
    f(&factory::<Radio, IRadioStatics>()?)
}

impl Radio {
    fn kind(&self) -> Result<Kind> {
        let mut out = Kind::default();
        unsafe { (self.vtable().kind)(self.as_raw(), &mut out) }.map(|| out)
    }

    fn state(&self) -> Result<State> {
        let mut out = State::default();
        unsafe { (self.vtable().state)(self.as_raw(), &mut out) }.map(|| out)
    }

    fn set_state(&self, state: State) -> Result<IAsyncOperation<Access>> {
        unsafe {
            let mut out = std::ptr::null_mut();
            (self.vtable().set_state)(self.as_raw(), state, &mut out).and_then(|| Type::from_abi(out))
        }
    }
}

fn radios() -> Result<Vec<Radio>> {
    let all: IAsyncOperation<IVectorView<Radio>> = statics(|s| unsafe {
        let mut out = std::ptr::null_mut();
        (s.vtable().radios)(s.as_raw(), &mut out).and_then(|| Type::from_abi(out))
    })?;
    Ok(all.get()?.into_iter().collect())
}

/// The ones this computer has, and whether they are on. Waits for Windows
pub fn all() -> Result<Vec<(Kind, bool)>> {
    let ask = || radios()?.iter().map(|r| Ok((r.kind()?, r.state()? == ON))).collect::<Result<Vec<_>>>();
    // The first question starts a service of Windows, and may come too early for it
    ask().or_else(|_| {
        std::thread::sleep(std::time::Duration::from_millis(500));
        ask()
    })
}

/// Whether Windows allowed it
pub fn turn(kind: Kind, on: bool) -> Result<bool> {
    let access: IAsyncOperation<Access> = statics(|s| unsafe {
        let mut out = std::ptr::null_mut();
        (s.vtable().request)(s.as_raw(), &mut out).and_then(|| Type::from_abi(out))
    })?;
    let mut done = access.get()? == ALLOWED;
    for r in radios()? {
        if done && r.kind()? == kind {
            done = r.set_state(if on { ON } else { OFF })?.get()? == ALLOWED;
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    /// Also on a computer without any of them: the list comes, empty
    #[test]
    fn asks_windows() {
        crate::sys::init_com();
        println!("radios: {:?}", super::all().unwrap());
    }
}
