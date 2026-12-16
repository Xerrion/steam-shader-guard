# Steam Shader Guard

[English](README.md) · Dansk

Behandler Steam de samme shaders, hver gang du vil spille? Hvis du bruger Linux
med NVIDIA-grafik, kan Shader Guard give hvert spil sin egen mappe til kompilerede
shaders (en *shadercache*). Steam fletter ikke filerne i denne mappe sammen.
En ny genvej beder Steam om at springe forbehandlingen af NVIDIA-shaders over,
indtil du lukker Steam igen.

**Løsningen er eksperimentel.** Der er ingen garanti for, at driveren genbruger
gemte shaders, at spillet slipper for at kompilere, eller at du får flere FPS.

## Kom hurtigt i gang med ét spil

Brug **den almindelige Steam-app på x86-64 Linux med NVIDIA-grafik**. Steam fra
Flatpak og Snap understøttes ikke. Log ind i Steam, og installer spillet først.
Luk derefter alle spil, og vælg **Steam → Afslut**. Steam kan stadig køre,
hvis du kun lukker vinduet.

### 1. Installer Shader Guard

Kør hele blokken i en terminal som din normale bruger, **uden `sudo`**. Brug en
kommandoskal, der understøtter `sh`-syntaks. Bruger du fish, så skriv `sh` først.
Du skal bruge `curl`, men ikke Rust. Du kan
[læse installationsscriptet](https://github.com/Xerrion/steam-shader-guard/blob/main/scripts/install.sh)
først eller [installere manuelt](#manuel-installation).

```sh
(
  installer=$(mktemp) || exit $?
  trap 'rm -f -- "$installer"' 0
  trap 'exit 1' HUP INT TERM
  curl -q -fsSL --proto '=https' --proto-redir '=https' -o "$installer" \
    https://raw.githubusercontent.com/Xerrion/steam-shader-guard/main/scripts/install.sh &&
  sh "$installer"
)
```

Scriptet kører først, når det er hentet uden fejl. Det henter den seneste stabile
udgave og kontrollerer programfilens SHA-256-kontrolsum, før det kører filen.
Se efter **Installation complete.** Nu har du genvejen **Steam (Shader Guard)**
i programmenuen. Installationen starter ikke Steam, ændrer ikke dine spil og
kopierer ingen shaders. Kør samme blok for at opdatere. Installationsprogrammet
overskriver ikke filer, du selv har ændret.

### 2. Find spillets ID

```sh
~/.local/bin/steam-shader-guard doctor
```

Find spillet på listen. **Erstat `2357570` (Overwatch 2) i eksemplerne med
tallet i kolonnen `Game ID` ud for dit spil.** Kolonnen `Steam shader folder`
viser, om Steam har en cachemappe til spillet. Den viser ikke, om du har sat
spillet op til at bruge Shader Guard.

### 3. Vælg, om du vil kopiere shaders før første spilstart

- **Start med en tom cache:** Gå direkte til trin 4. Det er den nemmeste løsning,
  især hvis der står `not found` under `Steam shader folder`. Spillet opbygger
  cachen, mens du spiller.
- **Prøv at genbruge gemte shaders:** Hvis der står `found`, og du har ekstra
  diskplads, så kør kommandoen herunder, **før du starter spillet med Shader
  Guard første gang**. Den kontrollerer filerne, laver en separat kopi og
  kontrollerer kopien. Originalerne bliver liggende. NVIDIA-driveren kan stadig
  have brug for at kompilere de samme shaders igen.

```sh
~/.local/bin/steam-shader-guard recover 2357570 --apply
```

Udelad `--apply`, hvis du først vil kontrollere pladsbehov, destination og
størrelsen på de enkelte shaderposter. Hverken kontrollen eller kopieringen
ændrer spillets indstillinger. Hvis spillets Shader Guard-mappe allerede findes,
overskriver `recover` den ikke.

### 4. Sæt spillet op

```sh
~/.local/bin/steam-shader-guard enable 2357570 --apply
```

Står der `Games set up: 1.` eller `Already set up: 1.`, er Shader Guard med i
spillets startindstillinger i Steam. Står der `Skipped`, har programmet bevaret
dine egne indstillinger. Se [eksisterende startindstillinger](#eksisterende-startindstillinger),
før du spiller.

### 5. Start Steam, og spil

Åbn **Steam (Shader Guard)** i programmenuen. Start derefter spillet som normalt
i Steam. Du kan også starte Steam med samme indstilling fra en terminal:

```sh
~/.local/bin/steam-shader-guard steam
```

**Sæt hvert spil op én gang. Brug den nye genvej, hver gang du starter Steam.**
Spillets startindstillinger vælger den separate cache. Genvejen styrer kun
Steams forbehandling i den aktuelle session. Din normale Steam-genvej er uændret.

**Sådan tjekker du resultatet:** Når spillet er startet, så se efter mappen
`nvidia` på den sti, som `enable` viste. Se også efter linjen
`Replay currently disabled on NVIDIA.` i Steams `logs/shader_log.txt` for den
aktuelle session. Ingen af delene viser, om driveren genbrugte en bestemt shader.

## Fortryd opsætningen

Luk først Steam og alle spil helt. **Begge kommandoer bevarer originalerne,
kopierne og de shaders, som spillet har gemt undervejs.**

Gendan startindstillingerne for ét spil, og behold programmet og genvejen:

```sh
~/.local/bin/steam-shader-guard disable 2357570 --apply
```

Eller fortryd alle automatiske ændringer af spil, og fjern programmet og genvejen:

```sh
~/.local/bin/steam-shader-guard uninstall --apply
```

Shader Guard bevarer ændringer, du har lavet efter opsætningen. Fjern selv
kommandoer, du har tilføjet manuelt, før du afinstallerer. Stopper afinstallationen,
så ret den fejl, programmet viser, og kør kommandoen igen. Slet ikke programmet
eller de oplysninger, det bruger til at gendanne startindstillingerne.

## Fejlfinding

| Hvad sker der? | Hvad kan du gøre? |
| --- | --- |
| Steam eller et spil kører stadig | Vælg **Steam → Afslut**, og luk også spil, der kører med Wine. Vent, til baggrundsprocesserne er færdige, og prøv igen. |
| `doctor` kan ikke finde Steam eller spillet | Tjek, at drevet med spilbiblioteket er monteret. Ligger Steam et andet sted, så prøv `doctor --steam-root /sti/til/Steam`. Vælg mappen med `steamapps` og `userdata`. |
| Genvejen starter ikke Steam | Prøv `steam`-kommandoen i trin 5 for at se fejlen. Den leder først efter `/usr/bin/steam`, så `/usr/games/steam` og derefter `steam` i mapper med absolutte stier på `PATH`. Sørg for, at skrivebordsmiljøet også kan finde programmet. `--steam-root` vælger kun datamappen. |
| Flere bruger Steam på computeren | Føj `--account 12345678` til `enable`. Erstat tallet med navnet på din kontos mappe under Steams `userdata`. |
| Der mangler shaderfiler eller diskplads | Spring kopieringen over, og brug `enable`. Vil du prøve igen, så brug en komplet NVIDIA-cache, og frigør den plads, forhåndsvisningen angiver. |
| Spillets Shader Guard-mappe findes allerede | Brug den eksisterende mappe. Vil du starte forfra, så luk Steam og alle spil. Flyt hele mappen `games/<game-id>` til en sikkerhedskopi, før du prøver `recover` igen. |
| `disable` eller `uninstall` kan ikke læse `localconfig.vdf` | Tilslut drevet igen, og monter det på samme sti som før. Tjek, at du kan læse den viste fil for Steam-kontoen, og prøv igen. Shader Guard bevarer oplysningerne til gendannelse. |
| En ændret genvej eller startindstilling kalder stadig Shader Guard | Fjern den manuelle henvisning, luk Steam, og prøv igen. Kan programmet ikke fjerne genvejen, så tjek, at du kan skrive til mappen med genvejen. |
| Spillet kompilerer stadig shaders | Tjek, at du har sat spillet op og startet Steam på ny med den nye genvej. Nye effekter og opdateringer af spil eller driver kan stadig kræve kompilering. |

### Eksisterende startindstillinger

Højreklik på spillet i Steam, og vælg **Egenskaber → Generelt → Startindstillinger**
(**Properties → General → Launch Options**). Er feltet allerede udfyldt, bevarer
`enable` teksten og viser den kommando, du selv kan tilføje. Er du i tvivl, så
lad feltet stå uændret.

Bruger du f.eks. `gamemoderun %command%`, så erstat kun `%command%` med den
linje, som `enable` viste. Resultatet skal se sådan ud:

```text
gamemoderun '/absolute/path/to/.local/bin/steam-shader-guard' run -- %command%
```

Brug den faktiske sti fra `enable`. Der må kun stå `%command%` én gang.
Har du selv valgt en anden NVIDIA-cachemappe, bruger spillet fortsat den.
Fortryd manuelle ændringer ved selv at gendanne de oprindelige startindstillinger.

## Flere spil og kommandoer

Gentag trin 2–4 for hvert spil. Vil du sætte **alle egnede installerede spil**
op for den valgte konto, så luk Steam og alle spil, og kør:

```sh
~/.local/bin/steam-shader-guard enable --all --apply
```

Kommandoen springer spil med startindstillinger og kendte hjælpeprogrammer som
Proton over. Den kopierer ingen shaders. Vælg for hvert spil, om du vil kopiere
før første spilstart med Shader Guard. Spil, du installerer senere, skal sættes
op separat.

**Se planen først:** Udelad `--apply` ved `install`, `recover`, `enable`,
`disable` eller `uninstall` for at se planen uden at ændre filer. Det er
valgfrit. `doctor` og `scan` læser kun filer. `steam` og `run` starter
programmer med det samme.

<details>
<summary>Kommandoer, andre mapper og JSON til scripts</summary>

Brug `~/.local/bin/steam-shader-guard --help` til at se kommandolisten eller
`~/.local/bin/steam-shader-guard enable --help` til at se mulighederne for
spilopsætning. Erstat `GAME_ID` med et tal fra `doctor`.

| Kommando | Formål |
| --- | --- |
| `install --apply` | Installer eller opdater programmet og genvejen. |
| `doctor` | Tjek Steam, og vis installerede spil og deres ID'er. |
| `scan GAME_ID` | Tjek, om poster i Steams NVIDIA-cache peger på forkerte steder i filerne. |
| `recover GAME_ID --apply` | Lav en separat, kontrolleret kopi af gemte shaders. |
| `enable GAME_ID --apply` | Sæt spillet op til at bruge Shader Guard på den valgte konto. |
| `steam` | Start Steam uden forbehandling af NVIDIA-shaders. |
| `run -- GAME` | Vælg spillets cache, og start spillet. Steam kalder normalt kommandoen for dig. |
| `disable GAME_ID --apply` | Fortryd automatisk opsætning af spillet for de konti, hvor Shader Guard har sat det op. |
| `uninstall --apply` | Fortryd automatisk opsætning, og fjern de installerede filer. |

`doctor`, `scan`, `recover` og `enable` accepterer `--steam-root /sti/til/Steam`.
Med `scan` og `recover` kan du i stedet vælge en cache direkte med `--source`.
Vælg NVIDIA-mappen, der normalt indeholder `GLCache`, ikke hele Steam-biblioteket.
Brug din egen sikkerhedskopi fra samme grafikkort og driver.

```sh
~/.local/bin/steam-shader-guard scan 2357570 --source /sti/til/backup/nvidiav1
~/.local/bin/steam-shader-guard recover 2357570 --source /sti/til/backup/nvidiav1 --apply
```

### Gemte filer

| Indhold | Standardplacering |
| --- | --- |
| Program | `~/.local/bin/steam-shader-guard` |
| Genvej | `~/.local/share/applications/steam-shader-guard.desktop` |
| Spillets cache | `~/.local/share/steam-shader-guard/games/<game-id>/nvidia/` |
| Kopirapport og liste over kopierede filer | `recovery.json` og `readonly-names.txt` ved siden af `nvidia/` |
| Oplysninger til gendannelse | `~/.local/state/steam-shader-guard/state.json` |

`XDG_DATA_HOME` og `XDG_STATE_HOME` vælger andre mapper til data og tilstand.
Tomme eller udefinerede værdier giver standardplaceringerne. I test kan du bruge
`SHADER_GUARD_HOME` til at vælge en anden hjemmemappe for Shader Guard uden at
ændre `HOME`. Brug absolutte stier.

Shader Guard beder om en NVIDIA-cache på 12 GB, medmindre du har angivet
`__GL_SHADER_DISK_CACHE_SIZE`. Det er ikke en grænse for mappens samlede størrelse.
Hvis `__GL_SHADER_DISK_CACHE_PATH` peger på en anden mappe end spillets normale
Steam-cache, bevarer Shader Guard dine cacheindstillinger.

Kopien bliver først synlig på destinationen, når den er kontrolleret. En tvungen
afbrydelse kan efterlade en skjult mappe med navnet `.shader-guard-*` ved siden
af destinationen. Fjern kun midlertidige mapper, når du har sikret dig, at der
ikke kører en kopiering.

### Scripts

`doctor`, `scan` og `recover` viser normalt læsbar tekst. Tilføj `--json` for
at få en JSON-rapport på stdout. Statusmeddelelser går til stderr. Kommandoerne
til opsætning og gendannelse skriver planer og resultater til stdout.

```sh
~/.local/bin/steam-shader-guard scan 2357570 --json > scan.json
```

Ugyldige argumenter, herunder gentagne eller ukendte tilvalg, giver afslutningskode
2 før filændringer. Andre fejl i Shader Guard giver kode 1. `run` og `steam`
lader det valgte program overtage processen. De sender `--help` og `--version`
videre. Et indledende `--` fungerer som skilletegn. Senere `--` og argumenter,
der ikke er gyldig UTF-8, sendes uændret videre. Shader Guard skelner ikke mellem
store og små bogstaver i navnene på Steam-indstillinger.

</details>

## Manuel installation

Hent `.tar.gz`-arkivet til x86-64 Linux og `SHA256SUMS` fra
[seneste udgivelse](https://github.com/Xerrion/steam-shader-guard/releases/latest).
Læg de to filer i en tom mappe, åbn en terminal i mappen, og kør:

```sh
sha256sum --check --ignore-missing SHA256SUMS
```

**Fortsæt kun, hvis der står `OK` ud for selve arkivet.** Pak det ud, og åbn en
terminal i den udpakkede mappe. Kontrollér indholdet, og installer programmet:

```sh
sha256sum --check SHA256SUMS &&
./steam-shader-guard install --apply
```

Stop, hvis en af kontrollerne fejler. Fortsæt med [trin 2](#2-find-spillets-id)
efter installationen. Arkivet indeholder programmet, vejledninger og licenser.
Du kan hente kildekoden separat på GitHub.

## Hvad er testet?

Programmet omgår [Steam-fejl #13622](https://github.com/ValveSoftware/steam-for-linux/issues/13622).
Det er ikke en officiel rettelse fra Valve eller NVIDIA. Steam kan ændre måden,
forbehandlingen styres på. Den oprindelige løsning kørte på CachyOS med et
RTX 5070 Ti og driver 615.71.09. Der er ikke lavet kontrollerede målinger af
spilydelse eller FPS med den udgivne programfil. Programmet understøtter ikke
cacher fra AMD eller Intel eller flytning af cacher mellem driverversioner.

I et [manuelt forsøg med Overwatch 2](https://github.com/Xerrion/steam-shader-guard/issues/7)
skrev spillet mindre til cachen ved næste start, men shadertrådene var stadig
aktive. [De efterfølgende undersøgelser](https://github.com/Xerrion/steam-shader-guard/issues/7#issuecomment-6384643050)
viste, at poster med samme nøgle kunne have forskelligt indhold. **Forsøget
brugte ikke selve Shader Guard-programmet.** En kontrolleret kopi beviser ikke,
at driveren genbruger indholdet. Manglende eller tvetydige data kan ikke genskabes
med sikkerhed. Se [testresultater og begrænsninger](https://github.com/Xerrion/steam-shader-guard/blob/main/VALIDATION.md).

Programmet sender ingen rapporter og opretter ingen netværksforbindelser.
Installationsscriptet henter filer fra GitHub. Steam bruger stadig sine egne
netværksforbindelser.

<details>
<summary>For udviklere: byg, test og udgiv</summary>

Brug kildekoden på Linux med Cargo og Rust 1.85 eller nyere. Testene bruger
midlertidige mapper, ikke dine Steam-indstillinger. De kræver ikke et grafikkort.
Kør kommandolinjetest som almindelig bruger uden Steam- eller Wine-processer i
samme procesnavnerum.

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked
```

Hvis du kan oprette bruger- og PID-navnerum uden administratorrettigheder, kan
du isolere testene sådan:

```sh
unshare --user --map-current-user --pid --fork --mount-proc cargo test --locked
```

Byg en statisk linket programfil til x86-64 Linux:

```sh
rustup target add x86_64-unknown-linux-musl
cargo build --release --locked --target x86_64-unknown-linux-musl
```

CI kontrollerer minimumskravet Rust 1.85 på Linux. CI kører test med Rust
1.99.0 på x86-64 Linux med GNU og musl. Derudover kontrollerer CI formatering,
Clippy, installationsscriptets syntaks og Python-værktøjerne. CI kører ved pull
requests, ved push til `main` og ved manuel start.

### Udgivelser

Opdater først `Cargo.toml`, `Cargo.lock`, ændringsloggen og relevante licensoplysninger.
Send et tag, der svarer til pakkens version, f.eks. `v0.2.1`, for at starte CI og
udgivelsen. En testudgave som `v0.2.1-rc.1` kræver også samme version i
`Cargo.toml` og markeres ikke som seneste stabile udgivelse. En ny kørsel
overskriver ikke eksisterende udgivelser.

Lokal pakning kræver Python 3.11 eller nyere og `readelf` fra binutils. Erstat
`v0.2.1` med det tag, der svarer til pakkens version:

```sh
rustup toolchain install 1.99.0 --profile minimal --target x86_64-unknown-linux-musl
python3 -m unittest discover -s tests -p 'test_*.py' -v
RUSTUP_TOOLCHAIN=1.99.0 python3 scripts/release.py package v0.2.1
```

Scriptet kontrollerer, at programmet er statisk linket og har den rigtige version.
Det lægger et versionsmærket arkiv, den separate programfil `steam-shader-guard`
og `SHA256SUMS` i `dist/`. Arkivet har egne kontrolsummer. Scriptet opretter ikke
tags og udgiver ikke noget. Kun det sidste job, som udgiver filerne, kan skrive
til projektet. Eksterne GitHub Actions er låst til bestemte commits.

</details>

## Licens

MIT. Se [LICENSE](LICENSE) og [licenser for afhængigheder](THIRD_PARTY_NOTICES.md).
Projektet har sin egen kode og bruger [noterne om cacheformatet](https://github.com/therontarigo/nvcachetools/blob/main/format.txt)
som dokumentation. Projektet har ingen tilknytning til Valve eller NVIDIA.
Udgivelserne indeholder ingen personlige Steam-indstillinger, shaderdata eller optagelser.
