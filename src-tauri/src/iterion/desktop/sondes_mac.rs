//! Un dossier ôté pendant qu'on l'ouvre : que rendent son numéro et son dossier du dessus ?

use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicU32, Ordering},
};

use super::*;

fn code<T>(done: std::io::Result<T>) -> i32 {
    done.map_or_else(|e| e.raw_os_error().unwrap_or(-1), |_| 0)
}

#[test]
fn un_dossier_ote_a_t_il_un_numero() {
    let dir = Dir::new();
    let folder = |rank: u32| dir.0.join(rank.to_string());
    let open = |rank| fs::OpenOptions::new().read(true).custom_flags(0x0010_0100).open(folder(rank));
    let above = |held: &fs::File| {
        // SAFETY : un dossier ouvert et une chaîne constante.
        let up = unsafe { openat(held.as_raw_fd(), c"..".as_ptr(), 0x0010_0000) };
        code(done(up))
    };
    fs::create_dir(folder(0)).unwrap();
    let held = open(0).unwrap();
    fs::remove_dir(folder(0)).unwrap();
    println!("\nRELEVÉ ôté après l'ouverture : numéro={} dessus={}", code(held.metadata()), above(&held));

    const ROUNDS: u32 = 20_000;
    let (asked, removed) = (AtomicU32::new(0), AtomicU32::new(0));
    let mut seen = BTreeMap::<String, u32>::new();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for rank in 1..=ROUNDS {
                while asked.load(Ordering::Acquire) < rank {
                    std::hint::spin_loop();
                }
                // De quoi balayer la fenêtre.
                (0..rank % 400).for_each(|_| std::hint::spin_loop());
                fs::remove_dir(folder(rank)).unwrap();
                removed.store(rank, Ordering::Release);
            }
        });
        for rank in 1..=ROUNDS {
            fs::create_dir(folder(rank)).unwrap();
            asked.store(rank, Ordering::Release);
            let opened = open(rank);
            let first = opened.as_ref().ok().map(|held| code(held.metadata()));
            while removed.load(Ordering::Acquire) < rank {
                std::hint::spin_loop();
            }
            let then = opened.as_ref().ok().map(|held| code(held.metadata()));
            *seen.entry(format!("ouvert={} numéro={first:?} puis={then:?}", code(opened))).or_default() += 1;
        }
    });
    for (what, count) in seen {
        println!("RELEVÉ {count} fois : {what}");
    }
}

unsafe extern "C" {
    fn openat(folder: i32, name: *const c_char, flags: i32, ...) -> i32;
}
