import { MCP2API } from '../sdk/mcp2api.ts'
import assert from 'node:assert/strict'
const client=new MCP2API(process.env.MCP2API_TOKEN,18344)
assert.equal((await client.list()).operations.length,2)
assert.equal((await client.search("records")).matches,2)
assert.equal((await client.inspect("chat.records")).id,"chat.records")
assert.equal((await client.call({id:"issues.records",args:{case:"mixed"}})).result.structuredContent.proof,42)
assert.equal((await client.run({calls:[{id:"issues.records",args:{case:"small"}}],combine:{aggregate:"count"}})).result.value,1)
console.log("TypeScript client passed")
const read={id:'issues.records',args:{case:'small'}}
assert.equal((await client.preview({calls:[read]})).strategy,"direct")
const result=await client.call({...read,compact:true})
assert.equal((await client.receipt(result.receipt)).state,'complete')
const job=await client.start({calls:[read]})
for(let i=0;i<100 && !(await client.status(job.execution)).complete;i++) await new Promise(r=>setTimeout(r,20))
assert.deepEqual((await client.result(job.execution)).result,await client.part(job.execution,0))
