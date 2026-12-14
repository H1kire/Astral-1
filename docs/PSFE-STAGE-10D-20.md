# PSFE Stage 10D-20 — remove hand-placed Solar System migration traps

## Finding

The Solar formation preset included nine pressure bumps centred at approximately 0.39, 0.72, 1.00, 1.52, 2.5, 5.2, 9.5, 19.2 and 30.1 AU. These locations closely matched the current Solar System's planetary orbits. The migration solver converted those preset bumps into restoring torques, so the final orbital architecture was partly encoded before the formation simulation began.

## Changes

- Removed all nine pre-seeded pressure bumps from the production Solar calibration preset.
- Kept pressure bumps available as explicit inputs for other disk scenarios and controlled experiments.
- Updated the PSFE model version to 10D-18.
- Raised the default short N-body encounter substep allowance from 20,000 to 100,000 so untrapped migration can be tested without prematurely aborting at the old cap.
- Replaced the regression test that expected nine Solar-aligned traps with a test requiring an empty preset trap list.
- Replaced the trap-strength score sweep with a full formation run on the smooth disk, checking eight bodies and gas mass conservation.

## Validation target

The smooth-disk run must finish migration and the direct encounter stage, form eight planets, and close the gas ledger. Its benchmark score is diagnostic; the model is not allowed to reintroduce orbit-centred traps merely to recover a higher score.

## Stage 10D-20.1 — thermal-front pressure structures

Removing the nine orbit-aligned bumps revealed that they were also the source of streaming-instability seed sites: disk evolution used them to reshape the pressure gradient before planetesimal formation. The model now derives pressure perturbations from five volatile condensation fronts (H₂O, NH₃, CO₂, CH₄ and CO). Each front radius is found by solving the disk's own temperature profile for its condensation temperature; widths are tied to the local gas scale height and radial grid resolution; amplitudes are tied to the disk's turbulence parameter. The Solar preset itself remains free of manually placed pressure bumps.
