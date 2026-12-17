"""Recompute results from packaged observations. Python 3 standard library."""
from pathlib import Path
import json,statistics,math
d=Path(__file__).resolve().parents[1]/'evidence'
def read(n):return json.loads((d/(n+'.json')).read_text())
def med(a):return round(statistics.median(a),4)
a=read('frontier')['results'];summary={}
for key,row in a.items():
    vals=row['raw'];assert med(v[0] for v in vals)==row['p50_p95_p99'][0]
    assert all(x[1]>0 for x in vals)
summary['timed_calls']=sum(len(x['raw']) for x in a.values())
summary["full_median_ms"]={k:med(v) for k,v in read("full").items()}
summary['times']={k:v['p50_p95_p99'] for k,v in a.items() if k.endswith('ms')}
summary['max_batch']=max(x[2].get('pending_batch',0) for k,v in a.items() for x in v['raw'])
summary['per_second']={k:round(x['throughput'],2) for k,x in a.items() if 'throughput' in x}
summary['stage_medians_us']={k:med(v[2][k] for v in a['v04/0ms']['raw']) for k in a['v04/0ms']['raw'][0][2]}
def stats(arr):
 x=sorted(arr);return [med(x),round(x[math.ceil(len(x)*.95)-1],4),round(x[math.ceil(len(x)*.99)-1],4)]
summary['context']={}
for k,v in read('context').items():
 a=v['samples'];assert len(a)==16 and v['upstream_calls']==18
 summary['context'][k]=dict(menu=v['menu'],discovery=v['discovery'],**{field:med(x[field] for x in a if x['n']==1000) for field in ['first','warm','args','result','bytes']},ms={n:stats(x['ms'] for x in a if x['n']==n) for n in [1000,50000]})
summary['proxy']={k:dict(ms=stats(x['ms'] for x in v),payload=med(x['payload_bytes'] for x in v),answer_tokens=med(x['answer_tokens'] for x in v)) for k,v in read('proxy').items()}
summary['memory']={k:dict(peak_kib=med(x['peak_kib'] for x in read('memory') if x['materialize']==m),processing_us=med(x['metrics']['processing_us'] for x in read('memory') if x['materialize']==m)) for k,m in [('stream',False),('base',True)]}
summary['simple_tokens']=stats(x['args']+x['result'] for x in read('simple'))
summary["cross"]={k:dict(ms=stats(x["ms"] for x in a),result_tokens=med(x["result_tokens"] for x in a)) for k,a in read("cross").items()}
summary['load_ms']=stats(read('load'))
summary['catalog']=read('catalog')
assert len(read('load'))==256 and read('scale')['pages'][-1]['answer']['input']==1000000
assert len(read('matrix'))==4 and all(x['refused_before_dispatch']==6 for x in read('matrix'))
assert read('lifecycle')['recovered']['complete'] and len(read('real'))==2
(d/'summary.json').write_text(json.dumps(summary,indent=2)+'\n')
for k in ['timed_calls','full_median_ms','stage_medians_us','proxy','memory','simple_tokens','load_ms']:print(k,summary[k])
for k,v in summary['context'].items():print(k,v)
