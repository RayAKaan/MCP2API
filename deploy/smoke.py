"""Run as the authorized client. Does not change the profile or execute a business read."""
from http.client import HTTPConnection
import os,json
client=HTTPConnection('127.0.0.1',int(os.getenv('MCP2API_PORT','8787')),timeout=15)
for path in ['/health/live','/health/ready','/metrics','/v1/tools']:
    client.request('GET',path,headers={'Authorization':'Bearer '+os.environ['MCP2API_TOKEN']})
    r=client.getresponse();data=r.read()
    if r.status!=200:raise SystemExit(f'{path} failed with HTTP {r.status}')
    if path=='/metrics' and json.loads(data)['version']!='0.4.0':raise SystemExit('version mismatch')
    if path=='/v1/tools' and not json.loads(data)['operations']:raise SystemExit('empty catalogue')
    print(path,'OK')
client.close()
