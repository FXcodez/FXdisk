# FXdesignz Global Design System Specification (`DESIGN.md`)

**Version:** 2.0.0  
**Target Environments:** Web Showcase, Cloud Web Apps, Desktop Pro Engines (NiceGUI, CustomTkinter)  
**Parent Brand:** FXdesignz FZC  
**Primary Brand Accent:** Crimson (`#AA182C`)  

---

## 1. Brand Identity & Sub-Brand Architecture

### 1.1 Visual Philosophy: Selective Spot Color
Both web and software applications adhere to the **Selective Spot Color** aesthetic:
* **Canvas & Hardware Imagery:** High-contrast architectural monochrome, desaturated charcoals, deep slates, and clean off-whites.
* **Spot Crimson Accent:** Brand Crimson (`#AA182C`) is strictly reserved for primary focal points—active navigation states, critical commit triggers, media transport controls, progress/slider fills, and signature brand marks.
* **Media Styling:** Visual imagery features desaturated grayscale elements accented by crimson focal points or fluid paint splashes.

### 1.2 Unified Sub-Brand Logo Lockup
All products share the signature **FX** chevron-stencil geometry:
```
[ Red F ] + [ Forward-Slanted Chevron X ] + [ Lowercase / Title Wordmark ]
                                            [ Sub-label / Version string ]
```
* **Parent Brand:** `FXdesignz` (Used on web platforms, proposals, formal footers).
* **Software Sub-Brands:** `FXsonic`, `FXbatch`, `FXpix`.
  * **Typographic Rule:** The `FX` emblem is followed immediately by the product name in medium/bold sans-serif at identical baseline height.
  * **Metadata Sub-label:** The software role or version (`V0.2.0`, `BATCH IMAGE RESIZER 2.5.0`) sits directly below in tracking-spaced uppercase (0.08em tracking, 9px–11px, desaturated gray).
* **Clearance Area:** Maintain at least 50% of the red icon width as clear padding around the lockup.

---

## 2. Shared Core Design Tokens

### 2.1 Color Tokens
```css
:root {
  /* Brand Crimson System */
  --fx-crimson:          #AA182C; /* Canonical Brand Crimson */
  --fx-crimson-hover:    #851221; /* Hover / Active interaction */
  --fx-crimson-active:   #6C0E1B; /* Depressed / Clicked */
  --fx-crimson-subtle:   rgba(170, 24, 44, 0.12); /* Subtle glow / active row tint */
  --fx-crimson-border:   #C72036; /* Accent borders & focus rings */

  /* Semantic Diagnostic States */
  --fx-status-ready:     #2ECC71; /* Green status indicator */
  --fx-status-warning:   #E67E22; /* Orange ambiguity/warning */
  --fx-status-error:     #AA182C; /* Crimson error state */
  --fx-status-info:      #3498DB; /* Blue informative notices */
}
```

### 2.2 Shared Typography Scale
* **Display & Primary Headers:** `Oswald`, sans-serif (Condensed, architectural, uppercase).
* **UI Controls & Body Text:** `Roboto` or `Inter`, sans-serif (Balanced legibility across screen sizes).
* **Tabular, Technical & Metadata:** `Roboto Mono`, `Consolas`, or `Droid Sans Mono` (Fixed-width numeric alignment).

---

## 3. Platform Execution Profiles

### Profile A: Web Showcase & Marketing (`web-profile`)
*Focus: Immersive storytelling, fluid motion, cinematic 3D renders, tactile floating pills.*

#### A.1 Geometry & Radii
* **Pill Geometry:** Interactive controls, navigation badges, and social clusters use pill/capsule shapes (`border-radius: 9999px` or `24px`).
* **Content Surfaces:** Floating modal cards and sidebar flyouts use `border-radius: 12px` to `16px`.

#### A.2 Navigation Rail (Floating Dock)
* **Desktop Layout:** Vertical floating dock pinned left, centered vertically.
* **Dock Container:** Translucent charcoal capsule background (`background: rgba(26, 26, 26, 0.75); backdrop-filter: blur(12px); border-radius: 9999px; padding: 12px 8px;`).
* **Icons:** Circular monochrome icon buttons (`44px × 44px`).
* **Active State:** Expands horizontally into a red capsule pill (`background: var(--fx-crimson); color: #FFF;`) displaying the active section label in uppercase Oswald (`(i) ABOUT`).
* **Mobile Layout:** Collapses to a sticky top navbar (`height: 60px`) featuring the horizontal logo lockup and a crimson/charcoal hamburger icon drawer.

#### A.3 Showcase Content Panels
* **Header Band:** Crimson solid header banner (`#AA182C`) with uppercase white Oswald headings (`ABOUT US`, `SERVICES`).
* **Card Body:** Clean off-white surface (`#F4F5F7` or `#FFFFFF`) with dark slate typography (`#1A1A1A`).
* **Section Dividers & Icons:** Monoline iconography paired with bold uppercase section tags (`OUR DNA`, `CREATIVE INNOVATION`).

#### A.4 Web Action Buttons
* **Pill CTAs:** Capsule buttons with `border-radius: 9999px; padding: 12px 28px; font-family: 'Oswald'; text-transform: uppercase;`.
  * **Primary:** Crimson fill (`#AA182C`) with white text.
  * **Secondary / Dark:** Charcoal fill (`#2D2D2D`) with white text, subtle white/slate hairline border, elevating on hover.

---

### Profile B: Pro Desktop & Web Utility Apps (`app-profile`)
*Focus: High-density data entry, split-pane workflows (NiceGUI, CustomTkinter), micro-radius precision, explicit Light/Dark parity.*

#### B.1 Theme Token Sets (Dual Mode Parity)

| Token Purpose | Dark Theme (Default) | Light Theme |
| :--- | :--- | :--- |
| **Window / Root Canvas** | `#141414` (Deep Jet) | `#F0F2F5` (Soft Gray) |
| **Panel / Card Container** | `#1E1E1E` (Elevated Slate) | `#FFFFFF` (Pure White) |
| **Surface Secondary / Table Header** | `#262626` | `#E8EAED` |
| **Input / Field Fill** | `#181818` | `#FFFFFF` |
| **Hairline Borders** | `#333333` | `#D1D5DB` |
| **Text - Primary** | `#F5F5F5` | `#1A1A1A` |
| **Text - Secondary / Sub-labels** | `#9E9E9E` | `#5F6368` |
| **Text - Highlight / Active** | `#FFFFFF` | `#AA182C` |
| **Selected Table Row** | `rgba(170, 24, 44, 0.18)` | `#FDECEE` (Soft Crimson Wash) |

#### B.2 Geometry & Radii
* **Architectural Micro-Radius:** Inputs, buttons, modals, and container panels strictly use `border-radius: 2px` to `4px`.
* **Zero Pill Buttons:** Never use full-pill rounded buttons in pro apps. Rectangular controls maximize click targets in compact utility toolbars.

#### B.3 Layout Structure & Grid
* **Header Bar:** Sub-brand lockup, quick path input, and primary utility actions.
* **Split Pane:** Primary data table/staging area on the left; detail inspector, cover art, or metadata diff view on the right.
* **Diagnostic Footer Strip:** Fixed 28px–32px bottom status bar showing theme switch, live operational states, and engine telemetry.

#### B.4 Application Controls Specification
* **Primary Commit CTA (e.g., `APPLY CHANGES`, `Batch Convert Images`):** Solid Crimson (`#AA182C`), uppercase bold white text, micro-radius `3px` to `4px`.
* **Secondary Utility Buttons (e.g., `BROWSE`, `DUPLICATES`, `Settings`):** Micro-radius neutral buttons with hairline borders.
* **Sliders & Toggles:** Crimson active track fill with circular high-contrast handle.
