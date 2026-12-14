//! One sealed exchange cut into its four pieces of work, for `tools/bench/wasm.mjs` to time from JavaScript (WebAssembly
//! has no clock of its own). `prepare` builds the two padded sets; each of the others does one piece and keeps
//! what the next needs.

use std::cell::RefCell;

use psi::derive::{self, Role};
use psi::{Receiver, Sealed, Sender, Wire};

#[derive(Default)]
struct Bench {
    owned: Vec<String>,
    seen: Vec<String>,
    sender: Option<Sender>,
    receiver: Option<Receiver>,
    sealed: Vec<Sealed>,
    blinded: Vec<Wire>,
    transformed: Vec<Wire>,
}

thread_local! {
    static BENCH: RefCell<Bench> = RefCell::new(Bench::default());
}

const SENDER: [u8; 32] = [1; 32];
const RECEIVER: [u8; 32] = [2; 32];

#[no_mangle]
pub extern "C" fn prepare(senders: u32, receivers: u32) {
    let (senders, receivers) = (senders as usize, receivers as usize);
    let sender_seed = derive::turn_seed(&SENDER, 9);
    let receiver_seed = derive::turn_seed(&RECEIVER, 9);
    let owned: Vec<String> = (0..senders.min(8)).map(|i| format!("L1:{i} {i}")).collect();
    let seen: Vec<String> = (0..receivers / 2).map(|i| format!("L1:{} {}", i % 64, i / 64)).collect();
    BENCH.with(|b| {
        let mut b = b.borrow_mut();
        b.owned = derive::pad(&owned, senders, &derive::subseed(&sender_seed, 0, 0, Role::Padding)).unwrap();
        b.seen = derive::pad(&seen, receivers, &derive::subseed(&receiver_seed, 0, 0, Role::Padding)).unwrap();
    });
}

#[no_mangle]
pub extern "C" fn tags() {
    BENCH.with(|b| {
        let mut b = b.borrow_mut();
        let payloads = vec![[0u8; 32]; b.owned.len()];
        let scalar = derive::sender_scalar(&derive::turn_seed(&SENDER, 9), 0, 0);
        let (sender, sealed) = Sender::start_sealed(&b.owned, &payloads, scalar).unwrap();
        b.sender = Some(sender);
        b.sealed = sealed;
    });
}

#[no_mangle]
pub extern "C" fn blind() {
    BENCH.with(|b| {
        let mut b = b.borrow_mut();
        let scalars = derive::receiver_scalars(b.seen.len(), &derive::turn_seed(&RECEIVER, 9), 0, 0);
        let (receiver, blinded) = Receiver::start(&b.seen, scalars);
        b.receiver = Some(receiver);
        b.blinded = blinded;
    });
}

#[no_mangle]
pub extern "C" fn answer() {
    BENCH.with(|b| {
        let mut b = b.borrow_mut();
        b.transformed = b.sender.as_ref().unwrap().answer(&b.blinded).unwrap();
    });
}

/// How many elements matched.
#[no_mangle]
pub extern "C" fn finish() -> u32 {
    BENCH.with(|b| {
        let b = b.borrow();
        b.receiver.as_ref().unwrap().open(&b.sealed, &b.transformed).unwrap().len() as u32
    })
}
