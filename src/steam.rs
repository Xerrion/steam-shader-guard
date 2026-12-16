use crate::vdf::{Value, Vdf};
use crate::*;
use std::collections::BTreeSet;

const PREFIX: [&str; 5] = ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"];
#[derive(Clone, Serialize)]
pub struct Game {
    pub appid: String,
    pub name: String,
    pub cache: PathBuf,
}

fn root(paths: &Paths, args: &SteamOptions) -> Result<PathBuf> {
    find_root(paths, args)?
        .ok_or_else(|| "Steam was not found. This tool needs the regular Linux Steam app, not Flatpak or Snap. If Steam is installed elsewhere, use --steam-root with its folder.".into())
}
fn unsupported_steam_path(path: &Path) -> bool {
    path.components().any(|part| {
        matches!(
            part.as_os_str().as_bytes(),
            b".var" | b"flatpak" | b"com.valvesoftware.Steam" | b"snap" | b"snapd"
        )
    })
}
fn find_root(paths: &Paths, args: &SteamOptions) -> Result<Option<PathBuf>> {
    let candidates = args.root.clone().map(|p| vec![p]).unwrap_or_else(|| {
        vec![
            paths.home.join(".local/share/Steam"),
            paths.home.join(".steam/root"),
            paths.home.join(".steam/steam"),
        ]
    });
    for path in candidates {
        let metadata = match fs::metadata(path.join("steamapps")) {
            Ok(metadata) => metadata,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        if metadata.is_dir() {
            let path = path.canonicalize()?;
            if unsupported_steam_path(&path) {
                return fail(
                    "This version cannot set up Flatpak or Snap Steam. Use the regular Linux Steam app instead.",
                );
            }
            return Ok(Some(path));
        }
    }
    Ok(None)
}

fn support_tool(id: &str, name: &str) -> bool {
    // SteamPlay's compat_tools (https://steamdb.info/app/891390/info/) and
    // shared dependencies. Titles can be localized, and games include PROTON VR.
    const IDS: &[&str] = &[
        "228980", // Steamworks Common Redistributables
        "1070560", "1391110", "1628350", "4183110", "4185400", "4690330", // Linux runtimes
        "1161040", "1826330", "3086180", // BattlEye, EasyAntiCheat, voice files
        "1493710", "2180100", "2230260", // Proton Experimental, Hotfix, Next
        "858280", "930400", "961940", "996510", "1054830", "1113280", "1245040", "1420170",
        "1580130", "1887720", "2348590", "2805730", "3658110", "4628710", "4628740",
    ];
    IDS.contains(&id)
        || [
            "Proton Experimental",
            "Proton Hotfix",
            "Proton Next",
            "Steam Linux Runtime",
            "Steamworks Common Redistributables",
        ]
        .iter()
        .any(|tool| name.eq_ignore_ascii_case(tool))
}

fn read_library_file(path: &Path) -> Result<Option<Vdf>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return fail(format!("Could not read {}: {e}", path.display())),
    };
    Vdf::parse(text)
        .map(Some)
        .map_err(|e| format!("Could not parse {}: {e}", path.display()).into())
}

fn add_manifest(
    games: &mut BTreeMap<String, Game>,
    apps: &Path,
    path: &Path,
    expected_id: &str,
) -> Result<()> {
    let Some(doc) = read_library_file(path)? else {
        return Ok(());
    };
    let id = doc.text(&["AppState", "appid"]).ok_or_else(|| {
        format!(
            "No game ID in {}. Try verifying the game's files in Steam.",
            path.display()
        )
    })?;
    valid_id(id).map_err(|e| format!("Invalid game ID in {}: {e}", path.display()))?;
    if id != expected_id {
        return fail(format!(
            "Game ID {id} does not match the file name: {}",
            path.display()
        ));
    }
    let name = doc.text(&["AppState", "name"]).unwrap_or("Unnamed game");
    if !support_tool(id, name) {
        games.insert(
            id.into(),
            Game {
                appid: id.into(),
                name: name.into(),
                cache: apps.join("shadercache").join(id).join("nvidiav1"),
            },
        );
    }
    Ok(())
}

pub fn games(root: &Path) -> Result<Vec<Game>> {
    games_for(root, None)
}

fn games_for(root: &Path, id: Option<&str>) -> Result<Vec<Game>> {
    if let Some(id) = id {
        valid_id(id)?;
    }
    let mut libraries = BTreeSet::from([root.to_path_buf()]);
    if let Some(doc) = read_library_file(&root.join("steamapps/libraryfolders.vdf"))? {
        if let Some(Value::Map(entries)) = doc.get(&["libraryfolders"]) {
            for value in entries.values() {
                if let Value::Map(m) = value {
                    if let Some(Value::Text(path)) = m.get("path") {
                        libraries.insert(PathBuf::from(path));
                    }
                }
            }
        }
    }
    let mut result = BTreeMap::new();
    for library in libraries {
        let apps = library.join("steamapps");
        if let Some(id) = id {
            let path = apps.join(format!("appmanifest_{id}.acf"));
            add_manifest(&mut result, &apps, &path, id)?;
            continue;
        }
        let entries = match fs::read_dir(&apps) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return fail(format!("Could not list {}: {e}", apps.display())),
        };
        for entry in entries {
            let entry = entry.map_err(|e| format!("Could not list {}: {e}", apps.display()))?;
            let name = entry.file_name();
            if let Some(id) = name
                .to_str()
                .and_then(|s| s.strip_prefix("appmanifest_")?.strip_suffix(".acf"))
            {
                add_manifest(&mut result, &apps, &entry.path(), id)?;
            }
        }
    }
    Ok(result.into_values().collect())
}
pub fn source(paths: &Paths, args: &CacheOptions) -> Result<PathBuf> {
    if let Some(path) = &args.source {
        return Ok(path.canonicalize()?);
    }
    games_for(&root(paths, &args.steam)?, Some(&args.id))?
        .pop()
        .map(|g| g.cache)
        .ok_or_else(|| {
            "That game was not found. Run doctor to see the IDs of your installed games.".into()
        })
}
fn account_config(root: &Path, account: Option<&str>) -> Result<PathBuf> {
    let mut candidates = Vec::new();
    for e in fs::read_dir(root.join("userdata"))? {
        let e = e?;
        let id = e.file_name().to_string_lossy().into_owned();
        if valid_id(&id).is_err() || account.is_some_and(|a| a != id) {
            continue;
        }
        let p = e.path().join("config/localconfig.vdf");
        if p.is_file() {
            candidates.push(p);
        }
    }
    if candidates.len() != 1 {
        return fail(
            "A single Steam account could not be selected. Make sure you signed in to Steam. If several accounts use this computer, add --account with the number of your folder under Steam's userdata folder.",
        );
    }
    let path = candidates.pop().unwrap();
    if path.is_symlink() {
        return fail(
            "Steam's settings file is a symbolic link. To keep that setup safe, change the game's launch options in Steam instead.",
        );
    }
    Ok(path)
}
pub fn doctor(paths: &Paths, args: &SteamOptions, json: bool) -> Result<()> {
    progress("Checking your Steam installation and saved shaders. Nothing will be changed.");
    let steam_root = root(paths, args)?;
    progress(format_args!("Steam folder: {}", steam_root.display()));
    let installed = paths.bin.is_file();
    let nvidia = Path::new("/proc/driver/nvidia/version").exists();
    if !json {
        println!("Steam: found.");
        println!(
            "Shader Guard: {}.",
            if installed {
                "installed"
            } else {
                "not installed yet"
            }
        );
        println!(
            "NVIDIA driver: {}.",
            if nvidia {
                "detected"
            } else {
                "not detected. This tool requires NVIDIA graphics"
            }
        );
        println!("\nYour installed games:");
        println!("{:<12} {:<21} Game", "Game ID", "Steam shader folder");
    }
    let games = games(&steam_root)?;
    let count = games.len();
    let mut output = Vec::new();
    for game in games {
        let found = game.cache.is_dir();
        if json {
            let private = paths.app(&game.appid);
            output.push(serde_json::json!({
                "appid": game.appid,
                "name": game.name,
                "steam_nvidia_cache_exists": found,
                "private_cache_exists": private.join("nvidia").is_dir(),
                "recovered_seeds_present": private.join("readonly-names.txt").is_file(),
            }));
        } else {
            println!(
                "{:<12} {:<21} {}",
                game.appid,
                if found { "found" } else { "not found" },
                game.name
            );
        }
    }
    if json {
        print_json(
            &serde_json::json!({"version":env!("CARGO_PKG_VERSION"),"steam_root":steam_root,
        "nvidia_driver_loaded":nvidia,
        "installed_launcher":installed,"applications":output,
        "scope":"native Steam on Linux; Flatpak/Snap unsupported; no GPU performance tuning"}),
        )?;
    } else if count == 0 {
        println!("No games found. Install a game in Steam, then run doctor again.");
    } else {
        println!("\nUse the number in 'Game ID' when a command asks which game to set up.");
        println!("A shader folder does not mean the game is already using Shader Guard.");
        if !installed {
            println!("First, install the tool with install --apply.");
        }
    }
    progress(format_args!(
        "Check finished. Games found: {count}. No files changed."
    ));
    Ok(())
}

fn desktop_quote(path: &Path) -> Result<String> {
    let text = path.to_str().ok_or(
        "The menu shortcut cannot use this folder name because it is not valid UTF-8 text.",
    )?;
    if text.contains(['\n', '\r']) {
        return fail(
            "The installation path contains a line break. Choose a home folder without line breaks in its name.",
        );
    }
    Ok(format!(
        "\"{}\"",
        text.replace('\\', "\\\\\\\\")
            .replace('"', "\\\\\\\"")
            .replace('`', "\\\\`")
            .replace('$', "\\\\$")
            .replace('%', "%%")
    ))
}
fn shell_quote(path: &Path) -> Result<String> {
    let text = path
        .to_str()
        .ok_or("Steam cannot use this tool's path because it is not valid UTF-8 text.")?;
    if text.contains(['\n', '\r', '%']) {
        return fail(
            "Steam cannot use the tool's path because it contains a line break or percent sign. Use a home folder without those characters.",
        );
    }
    Ok(format!("'{}'", text.replace('\'', "'\"'\"'")))
}
pub fn install(paths: &Paths, apply: bool) -> Result<()> {
    progress(if apply {
        "Installing Shader Guard and adding its Steam shortcut."
    } else {
        "Showing the installation plan. Nothing will be changed."
    });
    let icon = paths
        .data
        .parent()
        .ok_or("The application data folder could not be determined. Check XDG_DATA_HOME.")?
        .join("applications/steam-shader-guard.desktop");
    let desktop = format!(
        "[Desktop Entry]\nName=Steam (Shader Guard)\nComment=Start Steam without NVIDIA shader pre-processing. Set up games with Shader Guard first.\nExec={} steam %U\nIcon=steam\nTerminal=false\nType=Application\nCategories=Game;\n",
        desktop_quote(&paths.bin)?
    );
    println!(
        "Tool location: {}\nNew application-menu shortcut: Steam (Shader Guard)\nShortcut file: {}\nYour usual Steam shortcuts will stay unchanged.\nThis only installs the tool. It does not set up games, copy shaders or start Steam.",
        paths.bin.display(),
        icon.display()
    );
    if !apply {
        println!("Nothing changed. Add --apply when you are ready to install.");
        return Ok(());
    }
    progress(
        "Checking existing installation files. Files changed outside Shader Guard will not be overwritten.",
    );
    let _lock = lock(paths)?;
    let mut state = load_state(paths)?;
    let updates = [
        (
            paths.bin.clone(),
            fs::read(std::env::current_exe()?)?,
            0o755,
        ),
        (icon, desktop.into_bytes(), 0o644),
    ];
    let mut current_hashes = BTreeMap::new();
    for (path, _, _) in &updates {
        if path.is_symlink() {
            return fail(
                "An installation file is a symbolic link. Installation stopped to avoid replacing a file that belongs to another setup.",
            );
        }
        if path.try_exists()? {
            let current_hash = cache::digest_file(path)?;
            if !state
                .files
                .get(path)
                .is_some_and(|e| e.matches_hash(&current_hash))
            {
                return fail(format!(
                    "Installation stopped because this file already exists or was changed outside Shader Guard: {}. It was not overwritten.",
                    path.display()
                ));
            }
            current_hashes.insert(path.clone(), current_hash);
        }
    }
    for (path, bytes, mode) in updates {
        progress(format_args!("Installing file: {}", path.display()));
        let entry = state.files.entry(path.clone()).or_insert(ManagedFile {
            before: None,
            before_mode: mode,
            after_hash: String::new(),
            pending_hash: None,
        });
        let replacing = current_hashes.remove(&path);
        if let Some(current_hash) = &replacing {
            entry.after_hash.clone_from(current_hash);
        }
        entry.pending_hash = Some(hash(&bytes));
        atomic_json(&paths.state_file(), &state)?; // Journal before each reversible write.
        let tmp = crate::staged_file(&path, &bytes, mode)?;
        if let Some(expected) = replacing {
            if path.is_symlink() || cache::digest_file(&path)? != expected {
                return fail(format!(
                    "The file changed during installation and was not replaced: {}",
                    path.display()
                ));
            }
            crate::publish_file(tmp, &path)?;
        } else {
            let parent = File::open(path.parent().ok_or("Missing installation folder.")?)?;
            tmp.persist_noclobber(&path)?;
            parent.sync_all()?;
        }
        let entry = state
            .files
            .get_mut(&path)
            .ok_or("The saved installation record is missing. Installation stopped to avoid losing undo information.")?;
        entry.after_hash = entry
            .pending_hash
            .take()
            .ok_or("The saved installation check is missing. Installation stopped to avoid losing undo information.")?;
        atomic_json(&paths.state_file(), &state)?;
    }
    println!(
        "Shader Guard is installed. Your game settings have not changed.\n\
         Next: run doctor to find your game and its ID.\n\
         To reuse its saved shaders, run recover GAME_ID --apply before its first Shader Guard launch.\n\
         Then run enable GAME_ID --apply to set up that game. Replace GAME_ID with the number from doctor.\n\
         Finally, start 'Steam (Shader Guard)' from your application menu and play normally."
    );
    Ok(())
}

fn launch_key(id: &str) -> [&str; 7] {
    let [store, software, valve, steam, apps] = PREFIX;
    [store, software, valve, steam, apps, id, "LaunchOptions"]
}

fn edit_options<'a>(
    doc: &Vdf,
    options: impl Iterator<Item = (&'a str, Option<&'a str>)>,
) -> Result<Option<String>> {
    let keys: Vec<_> = options.map(|(id, value)| (launch_key(id), value)).collect();
    if keys.is_empty() {
        return Ok(None);
    }
    let changes: Vec<_> = keys
        .iter()
        .map(|(key, value)| (key.as_slice(), *value))
        .collect();
    doc.set_many(&changes).map(Some)
}

fn check_config(path: &Path, expected: &str) -> Result<()> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("Cannot read Steam settings at {}: {e}", path.display()))?;
    if text != expected {
        return fail(format!(
            "Steam's settings changed while this command was running: {}. Fully exit Steam, then try again.",
            path.display()
        ));
    }
    Ok(())
}

pub fn enable(paths: &Paths, args: &EnableOptions) -> Result<()> {
    if args.all == args.id.is_some() {
        return fail("Choose a game ID from doctor, or use --all to set up all eligible games.");
    }
    progress(if args.apply {
        "Preparing to set up games in Steam. This does not copy shaders or start Steam."
    } else {
        "Showing the game setup plan. Nothing will be changed."
    });
    let steam_root = root(paths, &args.steam)?;
    let config = account_config(&steam_root, args.account.as_deref())?;
    progress(format_args!(
        "Reading Steam settings from: {}",
        config.display()
    ));
    let selected = games_for(&steam_root, args.id.as_deref())?;
    if selected.is_empty() {
        return fail("No installed games matched. Run doctor to find your game's ID.");
    }
    let doc = Vdf::parse(fs::read_to_string(&config)?)?;
    if !matches!(doc.get(&PREFIX), Some(Value::Map(_))) {
        return fail(
            "This version cannot safely read your Steam settings. No game settings were changed.",
        );
    }
    let value = format!("{} run -- %command%", shell_quote(&paths.bin)?);
    let mut updates = Vec::new();
    let mut skipped = 0;
    let mut already = 0;
    for game in selected {
        let before = doc.text(&launch_key(&game.appid));
        if before.is_some_and(|s| !s.trim().is_empty()) {
            if before == Some(&value) {
                already += 1;
                println!(
                    "Already has Shader Guard launch options: {} (game ID {}). Left unchanged.",
                    game.name, game.appid
                );
                continue;
            }
            skipped += 1;
            println!(
                "Skipped {} (game ID {}): it already has launch options, so they were left unchanged.\nTo add Shader Guard yourself, keep your existing options and place this around the game's command:\n{value}",
                game.name, game.appid
            );
            continue;
        }
        println!("Game to set up: {} (game ID {}).", game.name, game.appid);
        println!(
            "Shader Guard will save this game's shaders in: {}",
            paths.app(&game.appid).join("nvidia").display()
        );
        updates.push(ManagedApp {
            config: config.clone(),
            appid: game.appid,
            before: before.map(str::to_owned),
            after: value.clone(),
        });
    }
    let modified = edit_options(
        &doc,
        updates
            .iter()
            .map(|app| (app.appid.as_str(), Some(app.after.as_str()))),
    )?;
    let original = doc.into_text();
    let connected = updates.len();
    println!(
        "Setup plan: {connected} to set up, {already} already set up, {skipped} with other launch options left unchanged."
    );
    if !args.apply {
        println!("Nothing changed. Add --apply when you are ready to save the game settings.");
        return Ok(());
    }
    progress(
        "Checking for running Steam or game processes, and checking the Shader Guard installation.",
    );
    require_idle()?;
    let _lock = lock(paths)?;
    let mut state = load_state(paths)?;
    if !state
        .files
        .get(&paths.bin)
        .is_some_and(|e| cache::digest_file(&paths.bin).is_ok_and(|hash| e.matches_hash(&hash)))
    {
        return fail(
            "Shader Guard is not installed or its installed file has changed. Run install --apply before setting up games.",
        );
    }
    let new_root = state.steam_roots.insert(steam_root);
    if let Some(modified) = modified {
        let ids: BTreeSet<_> = updates.iter().map(|app| app.appid.as_str()).collect();
        state
            .apps
            .retain(|app| app.config != config || !ids.contains(app.appid.as_str()));
        state.apps.extend(updates);
        progress(format_args!("Saving game settings: {}", config.display()));
        // Don't replace undo records for an obsolete plan. Check again at publication.
        check_config(&config, &original)?;
        atomic_json(&paths.state_file(), &state)?;
        crate::write_config(&config, &original, &modified)?;
        println!("Games set up: {connected}.");
    } else {
        // Even a skipped game can have a manual reference in a custom installation.
        if new_root {
            atomic_json(&paths.state_file(), &state)?;
        }
        println!("No new games were set up. Existing launch options were kept.");
    }
    println!(
        "Already set up: {already}. Games with other launch options left unchanged: {skipped}."
    );
    println!(
        "This command did not copy existing shaders. Use recover before the first Shader Guard launch if you want to reuse them."
    );
    if skipped > 0 {
        println!(
            "To add Shader Guard to a skipped game, follow the launch-option instructions above."
        );
    }
    if connected > 0 || already > 0 {
        println!(
            "Next: start 'Steam (Shader Guard)' from your application menu, then launch the game normally."
        );
    }
    println!("The game may still need to compile shaders it has not seen before.");
    Ok(())
}

// Match the executable itself, including quoted paths and commands nested in wrappers.
// A cache directory or a similarly named program is not a launcher.
fn uses_launcher(command: &str) -> bool {
    command.split([';', '|', '&', '(', ')', '`']).any(|part| {
        let mut words = part
            .split_ascii_whitespace()
            .map(|s| s.trim_matches(['\'', '"']))
            .peekable();
        let mut first = true;
        while let Some(word) = words.next() {
            if word
                .split_once('=')
                .is_some_and(|(name, _)| !name.contains('/'))
            {
                continue;
            }
            if (word == "steam-shader-guard" || word.ends_with("/steam-shader-guard"))
                && (first || matches!(words.peek().copied(), Some("run" | "steam")))
            {
                return true;
            }
            first = false;
        }
        false
    })
}

fn check_launchers(path: &Path, doc: &Vdf, restores: &BTreeMap<&str, Option<&str>>) -> Result<()> {
    let Some(Value::Map(apps)) = doc.get(&PREFIX) else {
        return Ok(());
    };
    for (id, app) in apps {
        let Value::Map(fields) = app else { continue };
        // Inspect the projected settings, not the managed commands we're about to undo.
        let option = match restores.get(id.as_str()) {
            Some(before) => *before,
            None => match fields.get("launchoptions") {
                Some(Value::Text(text)) => Some(text.as_str()),
                _ => None,
            },
        };
        if option.is_some_and(uses_launcher) {
            return fail(format!(
                "A Steam launch option for game {id} still uses Shader Guard in {}. Remove 'steam-shader-guard run' from that game's Launch Options box before uninstalling.",
                path.display()
            ));
        }
    }
    Ok(())
}

fn add_accounts(
    paths: &Paths,
    state: &State,
    configs: &mut BTreeMap<PathBuf, Vec<&ManagedApp>>,
) -> Result<()> {
    let mut roots = state.steam_roots.clone();
    if let Some(steam_root) = find_root(paths, &SteamOptions::default())? {
        roots.insert(steam_root);
    }
    for steam_root in roots {
        let userdata = steam_root.join("userdata");
        let accounts = match fs::read_dir(&userdata) {
            Ok(accounts) => accounts,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                return fail(format!(
                    "Cannot inspect Steam accounts at {}: {e}",
                    userdata.display()
                ));
            }
        };
        for account in accounts {
            let account = account?;
            let metadata = match fs::metadata(account.path()) {
                Ok(metadata) => metadata,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            if metadata.is_dir() {
                configs
                    .entry(account.path().join("config/localconfig.vdf"))
                    .or_default();
            }
        }
    }
    Ok(())
}

struct ConfigEdit {
    path: PathBuf,
    before: String,
    after: Option<String>,
}

struct UndoPlan {
    configs: Vec<ConfigEdit>,
    restored: usize,
}

fn plan_undo(paths: &Paths, state: &State, id: Option<&str>) -> Result<UndoPlan> {
    let mut configs: BTreeMap<PathBuf, Vec<&ManagedApp>> = BTreeMap::new();
    for app in &state.apps {
        if id.is_none_or(|id| app.appid == id) {
            configs.entry(app.config.clone()).or_default().push(app);
        }
    }
    if id.is_none() {
        add_accounts(paths, state, &mut configs)?;
    }
    let mut plan = UndoPlan {
        configs: Vec::new(),
        restored: 0,
    };
    for (path, entries) in configs {
        if !entries.is_empty() && path.is_symlink() {
            return fail(format!(
                "Steam's settings file is now a symbolic link: {}. Restore the original file, then try again.",
                path.display()
            ));
        }
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            // Only untracked accounts can legitimately have no settings file.
            Err(e) if entries.is_empty() && e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                return fail(format!(
                    "Cannot read Steam settings at {}: {e}. Make sure the Steam folder is available, then try again.",
                    path.display()
                ));
            }
        };
        let doc = Vdf::parse(text)
            .map_err(|e| format!("Cannot read Steam settings at {}: {e}", path.display()))?;
        let mut restores = BTreeMap::new();
        for app in entries {
            let current = doc.text(&launch_key(&app.appid));
            if current == Some(&app.after) {
                restores.insert(app.appid.as_str(), app.before.as_deref());
            } else if current.is_some_and(uses_launcher) {
                return fail(format!(
                    "The launch options for game {} were changed after setup and still use Shader Guard. Remove 'steam-shader-guard run' from its Launch Options box in Steam, then try again.",
                    app.appid
                ));
            } else if current != app.before.as_deref() {
                println!("Kept your changed launch options for game {}.", app.appid);
            }
        }
        if id.is_none() {
            check_launchers(&path, &doc, &restores)?;
        }
        plan.restored += restores.len();
        let after = edit_options(&doc, restores.into_iter())?;
        plan.configs.push(ConfigEdit {
            path,
            before: doc.into_text(),
            after,
        });
    }
    Ok(plan)
}

fn managed_file(path: &Path, record: &ManagedFile, binary: bool) -> Result<bool> {
    if !path.is_symlink() && record.matches_hash(&cache::digest_file(path)?) {
        return Ok(true);
    }
    if !binary
        && fs::read_to_string(path)?.lines().any(|line| {
            line.split_once('=').is_some_and(|(key, command)| {
                matches!(key.trim(), "Exec" | "TryExec") && uses_launcher(command)
            })
        })
    {
        return fail(format!(
            "A changed menu shortcut still uses Shader Guard. The tool was kept. Remove {} before uninstalling.",
            path.display()
        ));
    }
    Ok(false)
}

fn uninstall_files(paths: &Paths, state: &mut State) -> Result<()> {
    let mut files = std::mem::take(&mut state.files);
    // The installed command must remain usable if removing the shortcut fails.
    let binary = files.remove_entry(&paths.bin);
    let mut removed_files = 0;
    let mut restored_files = 0;
    let mut preserved_files = 0;
    for (path, record) in files.into_iter().chain(binary) {
        if !path.try_exists()? {
            continue;
        }
        if !managed_file(&path, &record, path == paths.bin)? {
            println!(
                "Kept a file changed outside Shader Guard: {}",
                path.display()
            );
            preserved_files += 1;
        } else if let Some(before) = record.before {
            progress(format_args!("Restoring original file: {}", path.display()));
            atomic_write(&path, &before, record.before_mode)?;
            restored_files += 1;
        } else {
            progress(format_args!("Removing installed file: {}", path.display()));
            fs::remove_file(&path)?;
            File::open(
                path.parent()
                    .ok_or("The installed file has no parent folder.")?,
            )?
            .sync_all()?;
            removed_files += 1;
        }
    }
    atomic_json(&paths.state_file(), state)?;
    println!(
        "Uninstall finished. Files removed: {removed_files}. Original files restored: {restored_files}. Changed files kept: {preserved_files}."
    );
    Ok(())
}

pub fn disable(paths: &Paths, id: &str, apply: bool) -> Result<()> {
    undo(paths, Some(id), apply)
}

pub fn uninstall(paths: &Paths, apply: bool) -> Result<()> {
    undo(paths, None, apply)
}

fn undo(paths: &Paths, id: Option<&str>, apply: bool) -> Result<()> {
    let uninstall = id.is_none();
    progress(match (uninstall, apply) {
        (true, true) => "Preparing to remove Shader Guard. All saved shaders will be kept.",
        (true, false) => "Showing what uninstall would remove. Nothing will be changed.",
        (false, true) => {
            "Preparing to stop using Shader Guard for this game. The tool and saved shaders will be kept."
        }
        (false, false) => {
            "Showing how this game's settings would be restored. Nothing will be changed."
        }
    });
    let _lock = if apply {
        progress("Checking for Steam and game processes before changing settings.");
        require_idle()?;
        Some(lock(paths)?)
    } else {
        None
    };
    let mut state = load_state(paths)?;
    let plan = plan_undo(paths, &state, id)?;
    if uninstall {
        for (path, record) in &state.files {
            if path != &paths.bin && path.try_exists()? {
                managed_file(path, record, false)?;
            }
        }
    }
    if !apply {
        println!(
            "Plan: undo Shader Guard's launch-option changes for {} saved game settings{}. All saved shaders will be kept.",
            plan.restored,
            if uninstall {
                " and remove the tool and its menu shortcut if they have not been changed"
            } else {
                ""
            }
        );
        println!("Nothing changed. Add --apply when you are ready.");
        return Ok(());
    }
    for edit in plan.configs {
        if let Some(after) = edit.after {
            progress(format_args!(
                "Restoring game settings: {}",
                edit.path.display()
            ));
            crate::write_config(&edit.path, &edit.before, &after)?;
        } else {
            check_config(&edit.path, &edit.before)?;
        }
    }
    // Don't forget any undo records until all selected accounts have been handled.
    state
        .apps
        .retain(|app| id.is_some_and(|id| app.appid != id));
    println!("Game settings restored: {}.", plan.restored);
    if uninstall {
        uninstall_files(paths, &mut state)?;
    } else {
        atomic_json(&paths.state_file(), &state)?;
        println!(
            "Finished checking this game's settings. The tool and its Steam shortcut were kept."
        );
    }
    println!(
        "All original and copied shader files were kept, including shaders created while playing."
    );
    Ok(())
}

pub fn game_environment(
    paths: &Paths,
    id: &str,
    env: &BTreeMap<String, OsString>,
) -> Result<BTreeMap<String, OsString>> {
    valid_id(id)?;
    let mut out = env.clone();
    if let Some(existing) = env.get("__GL_SHADER_DISK_CACHE_PATH") {
        let steam_suffix = format!("steamapps/shadercache/{id}/nvidiav1");
        if !existing.is_empty() && !Path::new(existing).ends_with(steam_suffix) {
            return Ok(out);
        }
    }
    let app = paths.app(id);
    let directory = app.join("nvidia");
    fs::create_dir_all(&directory)?;
    out.entry("__GL_SHADER_DISK_CACHE_SIZE".into())
        .or_insert_with(|| "12000000000".into());
    out.insert(
        "__GL_SHADER_DISK_CACHE_PATH".into(),
        directory.into_os_string(),
    );
    out.insert(
        "__GL_SHADER_DISK_CACHE_APP_NAME".into(),
        "shader_guard".into(),
    );
    let names = app.join("readonly-names.txt");
    if names.try_exists()? {
        let names = fs::read_to_string(names)?;
        let value = names.trim();
        if value.split(';').any(|name| {
            name.is_empty()
                || name.len() > 128
                || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        }) {
            return fail(
                "The list of copied shader files is invalid. The game was not started, so those files would not be used incorrectly.",
            );
        }
        out.insert(
            "__GL_SHADER_DISK_CACHE_READ_ONLY_APP_NAME".into(),
            value.into(),
        );
    } else {
        out.remove("__GL_SHADER_DISK_CACHE_READ_ONLY_APP_NAME");
    }
    Ok(out)
}
pub fn run_game(paths: &Paths, args: Vec<OsString>) -> Result<()> {
    if args.is_empty() {
        return fail(
            "No game command was provided. Normally you should set up the game with enable, then launch it in Steam.",
        );
    }
    let id = ["SteamAppId", "SteamGameId", "STEAM_COMPAT_APP_ID"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .ok_or(
            "The game ID is missing. Launch this game from Steam after setting it up with enable.",
        )?;
    let selected = [
        "__GL_SHADER_DISK_CACHE_PATH",
        "__GL_SHADER_DISK_CACHE_SIZE",
        "__GL_SHADER_DISK_CACHE_APP_NAME",
        "__GL_SHADER_DISK_CACHE_READ_ONLY_APP_NAME",
    ];
    let env = selected
        .iter()
        .filter_map(|k| std::env::var_os(k).map(|v| (k.to_string(), v)))
        .collect();
    let env = game_environment(paths, &id, &env)?;
    if let Some(path) = env.get("__GL_SHADER_DISK_CACHE_PATH") {
        progress(format_args!(
            "Starting game {id}. Saved shader folder: {}",
            Path::new(path).display()
        ));
    }
    progress(
        if env.contains_key("__GL_SHADER_DISK_CACHE_READ_ONLY_APP_NAME") {
            "Copied shader files are available for the game to reuse. New shaders may still need to compile."
        } else {
            "No copied shader files are set up. The game may need to compile shaders as you play."
        },
    );
    let mut cmd = Command::new(&args[0]);
    cmd.args(&args[1..]);
    for key in selected {
        cmd.env_remove(key);
    }
    cmd.envs(env);
    Err(cmd.exec().into())
}

fn native_steam(path: &Path) -> bool {
    !unsupported_steam_path(path)
        && path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0)
        && path
            .canonicalize()
            .is_ok_and(|target| !unsupported_steam_path(&target))
}

fn steam_on_path(path: &std::ffi::OsStr) -> Option<PathBuf> {
    std::env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("steam"))
        .find(|candidate| native_steam(candidate))
}

pub fn run_steam(args: Vec<OsString>) -> Result<()> {
    let path = ["/usr/bin/steam", "/usr/games/steam"]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| native_steam(path))
        .or_else(|| steam_on_path(&std::env::var_os("PATH")?))
        .ok_or("The regular Linux Steam app was not found. Check that steam is on PATH. Flatpak and Snap Steam cannot be used with this version.")?;
    progress("Starting Steam without NVIDIA shader pre-processing for this session.");
    progress(
        "Only games set up with enable will use Shader Guard's shader folders. Your usual Steam shortcuts are unchanged.",
    );
    Err(Command::new(path)
        .args(["+bShaderAllowReplayOnNVIDIA", "0"])
        .args(args)
        .exec()
        .into())
}

#[cfg(test)]
mod launch_tests {
    use super::*;

    #[test]
    fn steam_search_skips_nonexecutables_and_sandbox_launchers() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = ["no-exec", "snap/bin", "alias", "native bin"].map(|name| tmp.path().join(name));
        for dir in &dirs {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(dirs[0].join("steam"), "not executable").unwrap();
        let flatpak = tmp.path().join("flatpak");
        let native = dirs[3].join("steam");
        for file in [dirs[1].join("steam"), flatpak.clone(), native.clone()] {
            fs::write(&file, "#!/bin/sh\n").unwrap();
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::os::unix::fs::symlink(flatpak, dirs[2].join("steam")).unwrap();
        assert_eq!(
            steam_on_path(&std::env::join_paths(&dirs[..3]).unwrap()),
            None
        );
        assert_eq!(
            steam_on_path(&std::env::join_paths(dirs).unwrap()),
            Some(native)
        );
    }
}
