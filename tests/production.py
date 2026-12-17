from platform3 import *
import socket,shutil
with tempfile.TemporaryDirectory() as tmp:
 d=Path(tmp);cfg=d/'service.json';exe=d/'sample';shutil.copy(binary,exe)
 cli(cfg,'init');cli(cfg,'connect','local','--',exe,'sample-server')
 op=cli(cfg,'list')['operations'][0]
 cli(cfg,'grant',op['id'],op['revision'])
 subprocess.run([sys.executable,root/'deploy/scope.py',cfg,op['id']],check=True);base=json.loads(cfg.read_text());assert base['scopes']=={'reader':[op['id']]}
 def save(c=base):cfg.write_text(json.dumps(c));cfg.chmod(0o600)
 save()
 secret=secrets.token_hex(32)
 def start(token=secret,user='reader'):
    return subprocess.Popen([binary,'--config',cfg,'--principal',user,'serve','--production','--port','18372'],env={**os.environ,'MCP2API_TOKEN':token},stderr=subprocess.PIPE)
 def reject(*args):
    p=start(*args)
    try:
        msg=p.communicate(timeout=6)[1].decode()
        assert p.returncode and 'Error:' in msg and secret not in msg,msg
        print('refused',msg.strip())
    finally:
        if p.poll() is None:p.kill();p.wait()
 reject('abc');reject(secret,'owner')
 cfg.chmod(0o644);reject();save()
 d.chmod(0o755);reject();d.chmod(0o700)
 modified=json.loads(cfg.read_text());modified['servers']['local']['trusted_local']=True;save(modified);reject();save()
 save(dict(base,pins={'local':'0'*64}));reject();save()
 save(dict(base,reviewed={}));reject();save()
 url='http://127.0.0.1:18372'
 h=httpx.Client(base_url=url,headers={'Authorization':'Bearer '+secret},trust_env=False)
 def boot():
    p=start()
    for _ in range(100):
        if p.poll()!=None:raise RuntimeError(p.stderr.read())
        try:
            if h.get('/health/ready').status_code==200:return p
        except httpx.ConnectError:pass
        time.sleep(.05)
    p.kill();p.wait();raise AssertionError('timeout')
 p=boot();clients=[]
 try:
    subprocess.run([sys.executable,root/'deploy/smoke.py'],env={**os.environ,'MCP2API_PORT':'18372','MCP2API_TOKEN':secret},check=True)
    for route in ['/metrics','/health/ready','/health/live','/v1/tools','/openapi.json']:
        assert h.get(route).status_code==200
        for header in [{'Origin':'https://example.org'},{'Host':'other'},{'Authorization':'Bearer wrong'}]:
            assert h.get(route,headers=header).status_code==401
    c=dict(id=op['id'],view={'descending':True,'limit':5,'sort':'score'})
    v=h.post('/v1/call',json=c).raise_for_status().json()
    assert [x['id'] for x in v['result']['rows']]==[99,199,299,399,499]
    receipt='/v1/receipts/'+v['receipt']['id']
    assert h.get(receipt).status_code==200
    assert h.post('/v1/run',json=dict(mode='start',calls=[c])).status_code==422
    assert h.post('/v1/call',json={'id':'unknown'}).status_code==422
    assert h.post('/v1/call',json={'x':'x'*1048576}).status_code==413
    import concurrent.futures,statistics
    def check(i):
        t=time.monotonic()
        r=h.post('/v1/call',json=dict(**c,compact=True),timeout=35).raise_for_status().json()
        assert r['result']==v['result']
        return (time.monotonic()-t)*1000,r['receipt']
    t=time.monotonic()
    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:samples=list(pool.map(check,range(256)))
    assert len(set(x[1] for x in samples))==256
    times=sorted(x[0] for x in samples)
    print('256 checked requests, 8 clients, req/s',round(256/(time.monotonic()-t),2),'median, p95, p99 ms',statistics.median(times),times[243],times[253])
    (root/'evidence/load.json').write_text(json.dumps(times))
    for _ in range(32):
        s=socket.create_connection(('127.0.0.1',18372));clients.append(s)
        s.sendall(f'POST /v1/call HTTP/1.1\r\nHost: 127.0.0.1:18372\r\nAuthorization: Bearer {secret}\r\nContent-Type: application/json\r\nContent-Length: 20\r\n\r\n{{'.encode())
    time.sleep(.2)
    overloaded=h.get('/metrics');assert overloaded.status_code==503 and overloaded.headers['retry-after']=='1'
    for s in clients:s.close()
    time.sleep(.2)
    metrics=h.get('/metrics').raise_for_status().json();assert metrics['overloaded']>=1
    print('recovered',metrics)
 finally:
    for s in clients:s.close()
    p.terminate();assert p.wait(timeout=6)==0
 p=boot()
 try:
    assert h.get(receipt).status_code==200
    cli(cfg,'revoke',op['id'])
    assert h.get('/health/ready').status_code==503 and h.get('/health/live').status_code==200
    assert h.get(receipt).status_code==422 and h.post('/v1/call',json=c).status_code==422
 finally:p.terminate();assert p.wait(timeout=6)==0
 assert secret not in cfg.with_suffix('.receipts.jsonl').read_text()
 print('production startup, authentication, correctness, body limit, overload, restart, SIGTERM, revocation and job refusal passed')
