# MCP server, in-app assistant and 3D mouse (proposal for #112, a later feature)

Status: **later feature; proposal for the owner to approve before any work**. CONTEXT.md
(Later features) and ADR 0015 already fix the assistant's direction: it reads the open
study, shows each change before the user applies it, and acts only through the same
named, undoable setup commands as the Ribbon. This document turns that into three
separable pieces, each with what it needs and who decides.

## 1. MCP server: the study and its commands to an outside agent

An MCP (Model Context Protocol) server inside Fluidcraft, like SolidCraft's, lets an AI
agent the user runs drive the workflow.

| Exposed as | Contents |
|---|---|
| Resources (read-only) | the Design study tree with each branch's state and needs; the setup (materials, boundary conditions, initial conditions, mesh sizing, solve settings) in SI units with the study's display units; the Output bar's messages; the residual history; a plane's summary; the glossary |
| Tools that change the setup | one tool per named setup command (ADR 0015): Edit material, Edit scenario environment, Edit initial condition, Edit solve settings, Change length units, Change unit, Import geometry, Name faces, and each later dialog's command. Each returns what changed and is undoable with Edit → Undo |
| Tools that run things | Mesh and Solve, behind the same checks as the toolbar (environment file and case checks, #118/#202); long runs report progress and can be cancelled |
| Not exposed | Preferences, Security settings, deleting results, anything outside the Study folder |

- **Transport:** stdio when Fluidcraft is started by the agent (headless, no window), and
  a local socket the user switches on in Preferences when the window is open; off by
  default, local only, never listening on the network.
- **Consent:** in the window, a change requested over MCP shows the same "apply this?"
  step the assistant would, unless the user allows the session to apply directly.
- **Effort:** medium. The command layer exists (`src/bin/gui/commands.rs`); the work is a
  headless Workspace that runs the same commands, an MCP crate (licence check needed),
  and the consent step.

## 2. In-app assistant

A panel in the window that talks to a language model and uses the MCP tools above, with
the direction CONTEXT.md gives.

- **Needs from the owner:** which model provider(s), whose account and key, and what may
  leave the computer (the study's setup text; never geometry or results without asking).
  Without that, nothing here can be built responsibly.
- **Agent part once decided:** the panel, the change preview, and the "nothing leaves
  without permission" switch; the provider behind one small interface so a local model
  can be used too.

## 3. 3D mouse

Six-axis navigation of the viewport (orbit, pan, zoom) with a space mouse.

| Route | Platform | Licence | Notes |
|---|---|---|---|
| `libspnav` (spacenavd) | Linux, macOS | BSD | the open driver stack; a small C API, polled each frame |
| HID directly (`hidapi`) | all | BSD/MIT-style (exact version to check) | reads the device's reports without a vendor driver; per-model report layouts |
| The vendor's own SDK | Windows, macOS | proprietary terms | to avoid unless the owner accepts its licence |

- **Agent part:** map the six axes onto the existing camera (`camera_key` already orbits,
  pans and zooms in bounded steps); a Preferences page for speed and axis inversion; tests
  with recorded device reports.
- **Owner part:** the hardware to verify on, and which route.

## Order

1. MCP read-only resources (no risk; useful to agents at once).
2. MCP command tools with the consent step.
3. 3D mouse through `libspnav` on Linux (hardware needed to verify).
4. The assistant, once the provider question is answered.

## Decisions for the owner

1. Approve starting this "later" feature, and in which order.
2. The assistant's model provider, account and what data may leave the computer.
3. The 3D mouse route and the device to verify with.
