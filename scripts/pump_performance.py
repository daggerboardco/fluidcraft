"""Pump performance from one steady run's outputs (#13): head, hydraulic power,
shaft power and hydraulic efficiency, with every input stated.

    H   = (p_t,out - p_t,in) / (rho g)           head [m]
    P_h = rho g Q H = Q (p_t,out - p_t,in)       hydraulic power [W]
    P_s = T omega                                 shaft power [W], omega = 2 pi n / 60
    eta = P_h / P_s                               hydraulic efficiency

Inputs are SI: total pressures in Pa (area- or mass-flow-weighted averages at
the inlet and outlet stations, as the study's definition says), Q in m^3/s,
rho in kg/m^3, the impeller torque about its axis in N m (from OpenFOAM's
forces function object, the pressure and viscous parts summed), n in rpm.
Kinematic pressures (p/rho, as incompressible OpenFOAM writes) are converted
with --kinematic. It reads numbers, not OpenFOAM files: where they come from is
part of the study's definition (docs/proposals/pump-study.md).
"""
import argparse
import json
import math

G = 9.80665


def performance(p_in, p_out, flow, rho, torque, rpm, kinematic=False):
    if rho <= 0 or flow <= 0 or rpm <= 0:
        raise ValueError('density, flow rate and speed must be positive')
    if kinematic:
        p_in, p_out = p_in * rho, p_out * rho
    rise = p_out - p_in
    head = rise / (rho * G)
    hydraulic = flow * rise
    omega = 2 * math.pi * rpm / 60
    shaft = torque * omega
    if shaft <= 0:
        raise ValueError('the impeller torque must drive the flow (T omega > 0)')
    return {'head_m': head, 'hydraulic_power_w': hydraulic, 'shaft_power_w': shaft,
            'efficiency': hydraulic / shaft, 'omega_rad_s': omega}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ['p-in', 'p-out', 'flow', 'rho', 'torque', 'rpm']:
        parser.add_argument('--' + name, type=float, required=True)
    parser.add_argument('--kinematic', action='store_true', help='pressures are p/rho (m^2/s^2)')
    a = parser.parse_args()
    print(json.dumps(performance(a.p_in, a.p_out, a.flow, a.rho, a.torque, a.rpm, a.kinematic), indent=2))
