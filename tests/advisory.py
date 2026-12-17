"""Offline RustSec snapshot screening. Uses node-semver on explicit comparator ranges."""
from pathlib import Path
import tarfile,tomllib,sys,json,subprocess,hashlib
db=Path(sys.argv[1])
pkgs=tomllib.loads(Path('Cargo.lock').read_text())['package']
rows=[]
with tarfile.open(db) as t:
 for entry in t:
    if '/crates/' not in entry.name or not entry.name.endswith('.md') or not entry.isfile():continue
    raw=t.extractfile(entry).read().decode()
    if '```toml' not in raw:continue
    v=tomllib.loads(raw.split('```toml',1)[1].split('```')[0])
    ad=v['advisory']
    if ad.get('withdrawn'):continue
    for p in pkgs:
        if p['name']==ad['package']:
            ranges=v.get('versions',{})
            rows.append([p['name'],p['version'],ad['id'],ad.get('informational','vulnerability'),ranges.get('patched',[])+ranges.get('unaffected',[])])
code="""const sem=require('semver'),rs=JSON.parse(require('fs').readFileSync(0)); console.log(JSON.stringify(rs.filter(([p,v,id,typ,r])=>!r.some(x=>sem.satisfies(v,x.replaceAll(',',' '))))))"""
res=json.loads(subprocess.check_output(['node','-e',code],input=json.dumps(rows),text=True))
report=dict(db_sha256=hashlib.sha256(db.read_bytes()).hexdigest(),packages=len(pkgs),comparisons=len(rows),flags=res)
print(json.dumps(report,indent=2));Path('evidence/advisory.json').write_text(json.dumps(report,indent=2))
