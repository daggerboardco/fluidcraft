"""Generation-only dependency: CoolProp==7.2.0. Runtime uses committed SI tables."""
import json, math
from pathlib import Path
import CoolProp
from CoolProp.CoolProp import PropsSI
assert CoolProp.__version__ == '7.2.0'
root=Path(__file__).resolve().parents[1]/'data/fluids'
# Phase intervals are conservative supported single-phase envelopes, not general EOS limits.
entries=[('water','HEOS::Water',278.15,90,273.16,373.0,'H2O','liquid'),
 ('dry_air','HEOS::Air',253.15,120,250.0,380.0,'CoolProp dry-air mixture; fixed-reference-density approximation','gas'),
 ('therminol_66','INCOMP::T66',293.15,180,273.15,618.15,'Therminol 66 synthetic heat-transfer fluid; named product, not generic oil','liquid'),
 ('liquid_sodium','INCOMP::LiqNa',400.0,600,370.96,1156.0,'Na','liquid')]
for name,fluid,first,n,lo,hi,composition,phase in entries:
 samples=[]
 for i in range(n+1):
  t=first+i; rho=PropsSI('Dmass','T',t,'P',101325,fluid);mu=PropsSI('V','T',t,'P',101325,fluid)
  assert all(math.isfinite(v) and v>0 for v in (rho,mu))
  samples.append(dict(temperature_k=t,density_kg_m3=rho,dynamic_viscosity_pa_s=mu))
 errors=[0.,0.]
 for a,b in zip(samples,samples[1:]):
  t=(a['temperature_k']+b['temperature_k'])/2
  for j,(key,prop) in enumerate([('density_kg_m3','Dmass'),('dynamic_viscosity_pa_s','V')]):
   exact=PropsSI(prop,'T',t,'P',101325,fluid); errors[j]=max(errors[j],abs((a[key]+b[key])/2-exact)/exact)
 d=dict(schema_version=1,id=name,composition=composition,source=f'CoolProp 7.2.0 ({CoolProp.__gitrevision__}); {fluid}; https://github.com/CoolProp/CoolProp/tree/v7.2.0; conservative single-phase envelope; Therminol source: https://github.com/CoolProp/CoolProp/blob/v7.2.0/dev/incompressible_liquids/json/T66.json; sodium phase bounds: https://webbook.nist.gov/cgi/cbook.cgi?ID=C7440235&Units=SI&Mask=4',redistribution='Generated using MIT-licensed CoolProp; see LICENSES/CoolProp.txt',phase=phase,pressure_pa=101325.,single_phase_min_k=lo,single_phase_max_k=hi,samples=samples)
 (root/(name+'.json')).write_text(json.dumps(d,indent=2)+chr(10))
 print(name,'midpoint relative interpolation errors rho/mu',errors)
