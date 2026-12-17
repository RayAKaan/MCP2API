from platform3 import *
import shutil
js=Path(sys.argv[1]).resolve()
results=[]
with tempfile.TemporaryDirectory() as tmp:
 d=Path(tmp);folder=d/'empty';folder.mkdir()
 file=folder/'sample.txt';file.write_text('indigo 7462')
 for discover in (False,True):
    cfg=d/'config.json'
    c={'servers':{'local':dict(command=shutil.which('node'),args=[str(js),'--read-only',str(folder)],trusted_local=True,discover=discover)}}
    cfg.write_text(json.dumps(c));cat=cli(cfg,'list')
    reads=[o for o in cat['operations'] if o['read']]
    print(discover,cat['health'],[o['id'] for o in reads],flush=True)
    op=next(o for o in reads if o['id']=='local.read_text_file')
    cli(cfg,'grant',op['id'],op['revision'])
    v=cli(cfg,'call',op['id'],json.dumps(dict(path=str(file))))
    assert 'indigo 7462' in str(v['result'])
    results.append(dict(discover=discover,read_tools=len(reads),operation=op['id'],read_verified=True))
(root/'evidence/real.json').write_text(json.dumps(results,indent=2))
