# Linking SolidCraft and Fluidcraft (proposal for #92)

Status: **proposal for the owner to scope**. Changes in the SolidCraft repository are the
owner's call; nothing here touches it. ADR 0005 already makes SolidCraft's modelling core
Fluidcraft's geometry engine; this is about moving designs and boundary intent between
the two apps without a bare STEP/STL round trip.

## What is lost today

A STEP export carries solids and faces but not Fluidcraft's meaning: which faces are an
inlet, which bodies are the fluid, the design's parameters, or a name that survives the
next edit. An STL carries even less (named solids at best). Each re-export makes the user
pick faces again, and a parameter change in SolidCraft breaks every boundary assignment.

## The exchange: a design package

One folder (or one zip) that both apps read and write:

```text
<name>.fcx/
  manifest.json        format version, units (always SI metres in the file), frame (Z up, right-handed),
                       the source design and its revision, the parameters used
  model.step           the solids, as today
  faces.json           one entry per face: a persistent face id from SolidCraft's naming,
                       the body id, area and centroid (to re-find a face if an id is lost),
                       and optional tags: { "role": "inlet" | "outlet" | "wall" | …, "group": "…" }
  bodies.json          one entry per body: id, name, material hint (fluid / solid, a material name)
```

- **Persistent face ids** come from SolidCraft's own topological naming (the id a feature
  gives the faces it makes), not from STEP entity numbers, which change on every export.
- **Tags** are hints: Fluidcraft offers them as ready-made selections (like named STL
  solids today) and never applies a boundary condition the user did not confirm.
- **Units and frame** are fixed in the file, so the study's Unit system is only display.

## How it moves

| Step | First version | Later |
|---|---|---|
| SolidCraft → Fluidcraft | SolidCraft writes the package (a command, or `solidcraft-cli export --fluidcraft`); Fluidcraft's Import geometry reads it | a "Send to Fluidcraft" button opening the study directly |
| Re-import after an edit | Fluidcraft notices the package's revision changed and offers to replace the geometry; boundary conditions follow the persistent face ids; faces whose ids vanished are listed for the user to reassign | a live link: SolidCraft's control interface notifies Fluidcraft |
| Fluidcraft → SolidCraft | the fluid region made by Void fill (ADR 0005) goes back as a body in the package | — |
| Generating the fluid region in SolidCraft | Void fill already runs on SolidCraft's core (ADR 0005) | the same operation offered inside SolidCraft |

## A spike that proves it (agent work, after the go-ahead)

1. In SolidCraft (its CLI or control interface): build the pipe example's fluid region,
   export the package with persistent face ids and tags for the two caps.
2. In Fluidcraft: read the package, offer the tags as selections, assign the inlet and
   outlet, mesh and solve the laminar case.
3. Change the pipe's length parameter in SolidCraft, export again; Fluidcraft keeps both
   conditions by face id, and the solve still matches the Poiseuille reference.
4. Delete a cap in SolidCraft; Fluidcraft lists its condition as needing a new surface.

## Decisions for the owner

1. Whether SolidCraft may grow an export for this package (its repository, its format
   commitments), or whether Fluidcraft should derive the package from STEP + SolidCraft's
   CLI only.
2. Whether persistent face ids are exposed by SolidCraft today in a form another program
   may rely on.
3. One-way first (SolidCraft → Fluidcraft) or both ways from the start.
4. Whether the live link is wanted, or re-import on demand is enough.
