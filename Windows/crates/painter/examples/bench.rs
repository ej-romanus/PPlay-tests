//! How long each network takes on this graphics card, in every form that there is. It shows nothing and ends by itself after four
//! minutes at most.
//!
//!     bench.exe                the strongest card of this computer
//!     bench.exe <number>       another one of those that it lists
//!
//! It prints what it finds as it goes, and writes `bench.json` beside itself after each. `DirectML.dll` lies beside it, or Windows' own is taken.

// All of it is taken in here, as the painter keeps it to itself.
#[cfg(windows)]
#[path = "../src/nets/mod.rs"]
#[allow(dead_code, unused_imports)]
mod nets;

#[cfg(windows)]
fn main() {
    use std::fmt::Write;
    use std::time::{Duration, Instant};

    use nets::{Seen, Trial, Way};
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1};
    use windows::core::Interface;

    /// All of it ends after this, whatever is left.
    const MOST: Duration = Duration::from_secs(230);

    let began = Instant::now();
    // SAFETY: plain calls with objects that live.
    let adapters: Vec<IDXGIAdapter1> = unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().expect("graphics");
        (0..).map_while(|number| factory.EnumAdapters1(number).ok()).collect()
    };
    let about: Vec<(String, usize)> = adapters.iter().map(|adapter| {
        // SAFETY: as above.
        let desc = unsafe { adapter.GetDesc1() }.unwrap_or_default();
        (String::from_utf16_lossy(&desc.Description).trim_end_matches('\0').to_string(), desc.DedicatedVideoMemory)
    }).collect();
    for (number, (name, memory)) in about.iter().enumerate() { println!("card {number}: {name}, {} MB", memory >> 20) }
    let strongest = (0..about.len()).max_by_key(|number| about[*number].1).unwrap_or(0);
    let chosen = std::env::args().nth(1).and_then(|number| number.parse().ok()).filter(|number| *number < adapters.len()).unwrap_or(strongest);
    let Some(adapter) = adapters.get(chosen) else { println!("no graphics card"); return };
    // SAFETY: as above.
    let version = unsafe { adapter.CheckInterfaceSupport(&IDXGIDevice::IID) }.unwrap_or_default() as u64;
    let version = format!("{}.{}.{}.{}", version >> 48, version >> 32 & 0xFFFF, version >> 16 & 0xFFFF, version & 0xFFFF);
    let adapter: IDXGIAdapter = adapter.cast().expect("an adapter");
    // One with the driver's own threads, and one without them.
    let (usual, quiet) = match (Trial::new(&adapter, false), Trial::new(&adapter, true)) { (Ok(usual), Ok(quiet)) => (usual, quiet),
        (Err(error), _) | (_, Err(error)) => { println!("no device: {error}"); return } };
    println!("trying card {chosen}, driver {version}, sixteen bits: {}", if usual.has_half() { "yes" } else { "no" });
    println!("ways of its driver's own: {}\n", nets::own_ways(&adapter).join(", "));
    println!("{:<22}{:<24}{:>12}{:>9}{:>9}{:>9}{:>9}{:>9}   {:>9}   and what the card takes for one as time goes by", "network", "form", "film", "ready", "first",
        "best", "middle", "worst", "processor");

    let file = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|folder| folder.join("bench.json"))).unwrap_or_else(|| "bench.json".into());
    let mut lines: Vec<String> = Vec::new();
    let mut try_one = |name: &str, form: &str, size: (u32, u32), is_quiet: bool, seconds: f64| {
        if began.elapsed() > MOST { return }
        let trial = if is_quiet { &quiet } else { &usual };
        let Some(way) = Way::named(form) else { println!("there is no form {form}"); return };
        let says = format!("{form}{}", if is_quiet { ", quiet" } else { "" });
        let film = format!("{}x{}", size.0, size.1);
        let (wall, work) = (Instant::now(), processor());
        let mut line = format!("{{\"network\":\"{name}\",\"form\":\"{says}\",\"film\":\"{film}\"");
        match trial.watch(name, size, way, Duration::from_secs_f64(seconds)) {
            Ok(Seen { open, first, all }) => {
                let used = (processor() - work) / wall.elapsed().as_secs_f64() * 100.0;
                // The best, the middle and the worst of the last half, when all has settled.
                let mut late: Vec<f64> = all[all.len() / 2..].iter().map(|one| one.1).filter(|took| *took > 0.0).collect();
                late.sort_by(f64::total_cmp);
                let at = |place: f64| late.get(((late.len().max(1) - 1) as f64 * place) as usize).copied().unwrap_or(0.0);
                // One for about each tenth of the time.
                let goes: Vec<String> = (0..8).filter_map(|part| all.iter().find(|one| one.0 >= seconds * 125.0 * part as f64))
                    .map(|one| format!("{:.1}", one.1)).collect();
                println!("{name:<22}{says:<24}{film:>12}{open:>9.0}{first:>9.0}{:>9.2}{:>9.2}{:>9.2}   {used:>7.0} %   {}", at(0.0), at(0.5), at(0.95), goes.join(" "));
                let _ = write!(line, ",\"ready\":{open:.0},\"first\":{first:.0},\"best\":{:.3},\"middle\":{:.3},\"worst\":{:.3},\"processor\":{used:.0}", at(0.0),
                    at(0.5), at(0.95));
            }
            Err(error) => { println!("{name:<22}{says:<24}{film:>12}   {error}"); let _ = write!(line, ",\"error\":{:?}", error.to_string()); }
        }
        lines.push(line + "}");
        let json = format!("{{\"card\":{:?},\"driver\":\"{version}\",\"half\":{},\"results\":[{}]}}\n", about[chosen].0, usual.has_half(), lines.join(",\n"));
        if let Err(error) = std::fs::write(&file, json) { println!("{} can't be written: {error}", file.display()) }
    };

    let (hd, full, four) = ((1280, 720), (1920, 1080), (3840, 2160));
    // The parts for networks first: all there is of them takes seconds.
    for name in ["PPlay_Film", "PPlay_Anime", "ArtCNN_C4F16_Film", "ArtCNN_C4F32"] { for size in [full, hd, four] { try_one(name, "directml", size, false, 1.5) } }
    // Then how a shader of the large one gets on, with the driver's threads and without.
    for (form, is_quiet) in [("late 4x2 float", false), ("late 4x2 float", true), ("late 2x2 half", false), ("late 2x2 half", true)] {
        try_one("PPlay_Film", form, full, is_quiet, 12.0) }
    // And the smaller ones that films and drawings get.
    for name in ["ArtCNN_C4F16_Film", "CuNNy-4x16-DS", "FSRCNNX_x2_16-0-4-1", "Anime4K_Restore_CNN_M", "Anime4K_Restore_CNN_VL"] {
        for form in ["late 2x2 half", "late 4x2 float", "early 2x2 half", "late 2x2 half buffers"] { try_one(name, form, full, true, 2.0) }
    }
    println!("\n{:.0} seconds{}", began.elapsed().as_secs_f64(), if began.elapsed() > MOST { ", and not all of it was tried" } else { "" });
}

/// Seconds of the processor that this program has used.
#[cfg(windows)]
fn processor() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let (mut began, mut ended, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    // SAFETY: four places for four times.
    if unsafe { GetProcessTimes(GetCurrentProcess(), &mut began, &mut ended, &mut kernel, &mut user) }.is_err() { return 0.0 }
    [kernel, user].iter().map(|time| ((time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64) as f64 / 1e7).sum()
}

#[cfg(not(windows))]
fn main() { println!("This measures a graphics card, on Windows.") }
