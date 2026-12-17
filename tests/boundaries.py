from matrix import *
import httpx,secrets
def run():
 with tempfile.TemporaryDirectory() as tmp:
    profile=Path(tmp)/'test.json';log=Path(tmp)/'wire.log'
    def cmd(*args):return [binary,'--config',profile,*args]
    state={'servers':{s:dict(command=sys.executable,args=[str(Path(__file__).with_name('matrix.py')),str(log)],trusted_local=True) for s in ['alpha','beta']},'scopes':{'reader':['alpha.read','beta.read']}}
    def save():
        temp=profile.with_suffix('.tmp');temp.write_text(json.dumps(state));temp.replace(profile)
    save()
    ops=json.loads(subprocess.check_output(cmd('list')))['operations']
    assert len(ops)==12
    state['grants']={o['id']:o['revision'] for o in ops}
    save()
    token=secrets.token_hex(24)
    p=subprocess.Popen(cmd('--principal','reader','serve','--port','18447'),env={**os.environ,'MCP2API_TOKEN':token})
    try:
        h=httpx.Client(base_url='http://127.0.0.1:18447/v1/',trust_env=False,headers={'Authorization':'Bearer '+token},timeout=15)
        for _ in range(120):
            try:ops=h.get('tools').json()['operations'];break
            except httpx.ConnectError:time.sleep(.1)
        assert len(ops)==2
        def call(n):return {'id':'alpha.read','args':{'n':n},'compact':True}
        a=call(2);a.pop('compact')
        b={'id':'beta.read','args':{'n':1},'bindings':{'n':[0,'/structuredContent/value']}}
        plan={'calls':[a,b]}
        assert h.post('run',json=plan).status_code==422
        assert 'tools/call' not in log.read_text()
        state['transfers']=[dict(principal='reader',source='alpha.read',destination='beta.read',argument='n',pointer='/structuredContent/value')]
        save()
        assert h.post('preview',json=plan).json()['strategy']=='dependent'
        joined=h.post('run',json=plan).json()
        assert joined['result'][1]['content'][0]['text']=='2',joined
        b['bindings']['n'][0]=1
        assert h.post('run',json=plan).status_code==422
        print('Explicit transfer, sequential binding, cycle rejection and projection of scopes passed')
        events=[]
        def slow():events.append(h.post('call',json=call(7)).json())
        t=threading.Thread(target=slow);t.start()
        for _ in range(200):
            if log.read_text().count('tools/call')==3:break
            time.sleep(.01)
        assert t.is_alive() and log.read_text().count('tools/call')==3
        revoke=subprocess.Popen(cmd('revoke','alpha.read'))
        time.sleep(.15);assert revoke.poll() is None
        t.join();assert revoke.wait(timeout=8)==0
        receipt=events[0]['receipt']
        assert isinstance(receipt,str)
        assert h.get('receipts/'+receipt).status_code==422
        assert h.post('call',json=call(7)).status_code==422
        assert log.read_text().count('tools/call')==3
        owner=json.loads(subprocess.check_output(cmd('receipt',receipt)))
        assert owner['state']=='complete' and owner['attempted']==owner['returned']==1
        audit=subprocess.check_output(cmd('logs')).decode()
        assert token not in audit and '"args"' not in audit and '"pending"' in audit and '"refused"' in audit
        print('Live revocation waited for the admitted read, subsequent dispatch and receipt retrieval denied, evidence retained')
        state['servers']['alpha']['args'].append("revision-two")
        save()
        updated=json.loads(subprocess.check_output(cmd('list')))['operations']
        fresh=next(x['revision'] for x in updated if x['id']=='alpha.read')
        assert state['grants']['alpha.read']!=fresh
        state['grants']['alpha.read']=fresh
        save()
        assert h.get('receipts/'+receipt).status_code==422
        now=h.post('call',json=call(2)).raise_for_status().json()['receipt']
        assert h.get('receipts/'+now).raise_for_status().json()['state']=='complete'
        print('New approval permits new receipt only after operation revision changes')
    finally:p.terminate();p.wait(timeout=10)
run()
