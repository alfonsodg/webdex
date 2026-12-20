# Diagrams — webdex

| | |
|---|---|
| **Project** | webdex — Router that picks the lightest headless browser engine for each page, under a memory cap |
| **Version** | v0.1.0 |
| **Created** | 2026-12-20 |
| **Updated** | 2026-12-20 09:18 |
| **Author** | Alfonso de la Guardia Reyes |
| **Location** | `docs/DIAGRAMS.md` |

%% Updated: 2026-12-20 by Alfonso de la Guarda Reyes

The flows of [ARCHITECTURE.md](./ARCHITECTURE.md), in the same order and with
the same components. This is the only document of the project that carries
Mermaid diagrams.

## Color palette

```mermaid
graph TB
    classDef primary fill:#3b82f6,color:#fff,stroke:#1d4ed8
    classDef success fill:#10b981,color:#fff,stroke:#059669
    classDef warning fill:#f59e0b,color:#000,stroke:#d97706
    classDef danger fill:#ef4444,color:#fff,stroke:#dc2626
    classDef neutral fill:#6b7280,color:#fff,stroke:#4b5563
    classDef info fill:#8b5cf6,color:#fff,stroke:#7c3aed

    A["Primary"]:::primary
    B["Success"]:::success
    C["Warning"]:::warning
    D["Danger"]:::danger
    E["Neutral"]:::neutral
    F["Info"]:::info
```

## Read flow

```mermaid
graph TB
    classDef input fill:#3b82f6,color:#fff,stroke:#1d4ed8
    classDef process fill:#8b5cf6,color:#fff,stroke:#7c3aed
    classDef engine fill:#10b981,color:#fff,stroke:#059669
    classDef decision fill:#f59e0b,color:#000,stroke:#d97706
    classDef failure fill:#ef4444,color:#fff,stroke:#dc2626

    URL(["🌐 URL to read"]):::input --> FORCED{"Engine forced<br/>with --engine?"}:::decision
    FORCED -->|yes| ATTEMPT["⚙️ Attempt<br/>launch · read · measure"]:::process
    FORCED -->|no| PROBE["🔍 Probe<br/>plain HTTP, no browser"]:::process
    PROBE --> SIGNALS["Signals<br/>text length · script weight<br/>SPA shell · bot wall · exotic APIs"]:::process
    SIGNALS --> CHOOSE{"First engine of the ladder<br/>that fits the signals"}:::decision
    CHOOSE -->|"static"| TINY["tinybrowser<br/>lightest"]:::engine
    CHOOSE -->|"needs JavaScript"| LP["lightpanda"]:::engine
    CHOOSE -->|"bot protected<br/>or probe failed"| OBS["obscura"]:::engine
    CHOOSE -->|"exotic APIs"| CHR["chrome<br/>heaviest"]:::engine
    TINY --> ATTEMPT
    LP --> ATTEMPT
    OBS --> ATTEMPT
    CHR --> ATTEMPT
    ATTEMPT --> JUDGE{"Judge<br/>usable page?"}:::decision
    JUDGE -->|"ok"| RESULT(["✅ Page and metadata<br/>engine · attempts · peak · time"]):::input
    JUDGE -->|"failed · unusable<br/>over budget · timed out"| NEXT{"Forced engine<br/>or top of the ladder?"}:::decision
    NEXT -->|no| HEAVIER["⬆️ Escalate once<br/>next heavier engine"]:::process
    HEAVIER --> ATTEMPT
    NEXT -->|yes| REPORT(["❌ Report every attempt<br/>with its reason"]):::failure
```

## Corpus comparison

```mermaid
graph TB
    classDef input fill:#3b82f6,color:#fff,stroke:#1d4ed8
    classDef process fill:#8b5cf6,color:#fff,stroke:#7c3aed
    classDef engine fill:#10b981,color:#fff,stroke:#059669
    classDef decision fill:#f59e0b,color:#000,stroke:#d97706
    classDef failure fill:#ef4444,color:#fff,stroke:#dc2626
    classDef neutral fill:#6b7280,color:#fff,stroke:#4b5563

    LIST[("📄 Page list<br/>corpus/urls.txt · corpus/peru.txt")]:::input --> PAGE{"Every URL<br/>of the list"}:::decision

    subgraph SIDES["Both sides are read the same way, one attempt each"]
        REF["Reference read<br/>Chrome by default"]:::engine
        ENG["Engine under test<br/>Obscura by default"]:::engine
    end

    PAGE --> REF
    PAGE --> ENG
    REF --> REFC{"Reference produced<br/>a comparable document?"}:::decision
    REFC -->|no| EXCL[("🚫 reference_error<br/>excluded, never an engine failure")]:::neutral
    REFC -->|yes| ENGC{"Engine produced<br/>a comparable document?"}:::decision
    ENGC -->|no| ERR[("❌ engine_error<br/>reason and engine diagnostics")]:::failure
    ENGC -->|yes| TEXT["Comparable text<br/>visible words only"]:::process
    TEXT --> NORM["Normalize<br/>lowercase · collapse whitespace"]:::process
    NORM --> SIM["Multiset Jaccard<br/>shared words over words between them"]:::process
    SIM --> PASS{"Similarity reaches the threshold<br/>0.95 by default"}:::decision
    PASS -->|yes| OK[("✅ pass")]:::engine
    PASS -->|no| FAIL[("⚠️ fail<br/>similarity below the threshold")]:::failure
    EXCL --> REPORT[("📊 Report<br/>pages · compared · passed · failed · excluded<br/>pass rate · medians · one entry per page")]:::input
    ERR --> REPORT
    OK --> REPORT
    FAIL --> REPORT
```

## Actions probe

```mermaid
graph TB
    classDef input fill:#3b82f6,color:#fff,stroke:#1d4ed8
    classDef process fill:#8b5cf6,color:#fff,stroke:#7c3aed
    classDef engine fill:#10b981,color:#fff,stroke:#059669
    classDef decision fill:#f59e0b,color:#000,stroke:#d97706
    classDef failure fill:#ef4444,color:#fff,stroke:#dc2626
    classDef neutral fill:#6b7280,color:#fff,stroke:#4b5563

    CLI(["🧪 webdex actions<br/>--engine or --all"]):::input --> FIX["Fixture server<br/>loopback page with a form"]:::process

    subgraph DRIVE["One engine, driven over CDP"]
        START["Start the engine in CDP mode<br/>tinybrowser · lightpanda · obscura · chrome"]:::engine
        OPEN["Open a page target<br/>and navigate to the fixture"]:::process
        PLAN["Eleven steps<br/>evaluate · type · click · waitFor · read"]:::process
    end

    FIX --> START
    START --> OPEN
    OPEN --> PLAN
    PLAN --> STEP{"Step carried out?"}:::decision
    STEP -->|yes| VALUE["Record what it produced<br/>and how long it took"]:::process
    STEP -->|no| WHY["Record why it failed<br/>and keep going"]:::failure
    VALUE --> NEXT{"More steps?"}:::decision
    WHY --> NEXT
    NEXT -->|yes| PLAN
    NEXT -->|no| VERDICT{"Verdict"}:::decision
    VERDICT -->|"every step ran"| ACTS[("✅ acts")]:::engine
    VERDICT -->|"some ran"| PARTIAL[("⚠️ partial")]:::decision
    VERDICT -->|"none ran"| UNSUP[("❌ unsupported")]:::failure
    ACTS --> OUT[("📋 Matrix or JSON<br/>per step results · peak · duration · diagnostics")]:::input
    PARTIAL --> OUT
    UNSUP --> OUT
```

## From a page that does not load to a fix

```mermaid
graph TB
    classDef input fill:#3b82f6,color:#fff,stroke:#1d4ed8
    classDef process fill:#8b5cf6,color:#fff,stroke:#7c3aed
    classDef decision fill:#f59e0b,color:#000,stroke:#d97706
    classDef ok fill:#10b981,color:#fff,stroke:#059669

    RUN(["📊 A corpus run"]):::input --> NOTPASS{"Page is not a pass"}:::decision
    NOTPASS --> REASON["Read the reason<br/>it ends with the engine's diagnostics"]:::process
    REASON --> REF{"Does the reason start<br/>with reference:?"}:::decision
    REF -->|yes| EXCLUDE["Withdraw the page from the list<br/>note in the file · comment in the issue"]:::process
    REF -->|no| CLASS{"Class of failure"}:::decision
    CLASS -->|"bot wall on both sides"| EXCLUDE
    CLASS -->|"site block"| KNOWN["Accept as a known block"]:::process
    CLASS -->|"engine defect"| ISSUE["Open an issue in the fork<br/>URL · build · command · error"]:::process
    ISSUE --> TEST["Write a failing test<br/>in the crate it touches"]:::process
    TEST --> FIX["Fix it"]:::process
    FIX --> VALID["Validate: focused nextest<br/>full render nextest · obstacle course 33/33"]:::process
    VALID --> REMEASURE(["🔁 Run the corpus twice<br/>a change counts when both agree"]):::ok
    EXCLUDE --> REMEASURE
    KNOWN --> REMEASURE
```

## Release and packaging

```mermaid
graph TB
    classDef input fill:#3b82f6,color:#fff,stroke:#1d4ed8
    classDef process fill:#8b5cf6,color:#fff,stroke:#7c3aed
    classDef ok fill:#10b981,color:#fff,stroke:#059669
    classDef neutral fill:#6b7280,color:#fff,stroke:#4b5563

    TAG(["🏷️ git tag vX.Y.Z and push"]):::input --> SRC["Source at the tag"]:::process
    SRC --> BUILD["Build the static binary<br/>x86_64-unknown-linux-musl"]:::process
    BUILD --> SMOKE["Prove it answers<br/>webdex engines --json"]:::process
    SMOKE --> TARBALL["Tarball and its SHA-256"]:::process
    SMOKE --> DEB["Debian package"]:::process
    SMOKE --> RPM["RPM package"]:::process
    TARBALL --> RELEASE(["📦 GitHub Release<br/>.tar.gz · .sha256 · .deb · .rpm"]):::ok
    DEB --> RELEASE
    RPM --> RELEASE
    SRC --> IMAGE["Container image build<br/>same tag, another workflow"]:::neutral
    IMAGE --> SCAN["Trivy scan, non-blocking<br/>nothing is published or deployed"]:::neutral
```

## Glossary

| Term | Definition |
| --- | --- |
| Probe | The plain HTTP request made before an engine is chosen |
| Ladder | The engines from lightest to heaviest: tinybrowser, Lightpanda, Obscura, Chrome |
| Attempt | One run of one engine on one page, measured |
| Judge | The rules that decide whether an attempt produced a usable page |
| Comparable document | A document that is not over budget, not timed out, not a challenge page and has visible text |
| Comparable text | The visible words of a document, without link markers or reference lists |
| Multiset Jaccard | Shared words divided by the words the two texts have between them, counting repeats |
| Threshold | The similarity a page must reach to pass; 0.95 by default |
| reference_error | A page the reference engine could not read; excluded from the comparison |
| engine_error | A page the engine under test could not turn into a comparable document |
| Verdict | What the actions probe proved about an engine: `acts`, `partial` or `unsupported` |
| CDP | Chrome DevTools Protocol, the protocol used to drive an engine step by step |
