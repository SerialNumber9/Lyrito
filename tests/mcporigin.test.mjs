import test from "node:test";
import assert from "node:assert/strict";
import "../web/mcporigin.js";

const digest = "a".repeat(64);
const service = {url:"https://example.org/mcp/", service:"demo"};
const now = Date.UTC(2026,11,27);
const stamp = new Date(now).toISOString();
function fixture(){
  return {schemaVersion:1, source:"https://mcporigin.dev/", builtAt:stamp, entries:[
    {server:"demo", url:service.url, sha256:digest, evidence:{
      status:"matched", tier:"first-party", relativeTo:"Example", generatedAt:stamp, readAt:stamp
    }}]};
}
const resolve = report => McpOrigin.resolve(report, digest, service, now);

test("joins only the exact reviewed configuration and endpoint",()=>{
  const report=fixture();
  assert.equal(resolve(report).name,"Example");
  for(const changes of [{sha256:"b".repeat(64)}, {server:"other"}, {url:service.url+"edit"}, {url:service.url.slice(0,-1)}]){
    const changed=fixture();
    Object.assign(changed.entries[0],changes);
    assert.equal(resolve(changed).status,"unavailable");
  }
  report.entries.push(report.entries[0]);
  assert.equal(resolve(report).status,"unavailable");
});

test("rejects stale publication, snapshot, reading and future dates",()=>{
  for(const key of ["builtAt","generatedAt","readAt"]){
    for(const hours of [-169,1]){
      const report=fixture();
      (key==="builtAt"?report:report.entries[0].evidence)[key]=new Date(now+hours*3600000).toISOString();
      assert.equal(resolve(report).status,"stale");
    }
  }
});

test("missing data, unsafe labels and warnings never inherit first-party labels",()=>{
  const report=fixture(), e=report.entries[0].evidence;
  assert.equal(resolve(null).status,"unavailable");
  e.relativeTo="<img onerror=alert(1)>";
  assert.equal(resolve(report).name,"");
  e.relativeTo="Example";
  for(const tier of ["warning","unconfirmed"]){
    e.tier=tier;
    assert.equal(resolve(report).status,tier);
    assert.equal(resolve(report).name,"");
  }
  e.status="not_found";
  assert.deepEqual(resolve(report),{status:"not_found"});
});

test("one fixed feed request, no credentials, tolerates offline or malformed content",async t=>{
  const report=fixture();
  const fetch=t.mock.method(globalThis,"fetch",async()=>Response.json(report));
  assert.deepEqual(await McpOrigin.load(),report);
  const [url,opts]=fetch.mock.calls[0].arguments;
  assert.equal(url,"https://serialnumber9.github.io/Lyrito-Registry/mcp-origin.json");
  assert.equal(opts.credentials,"omit");
  assert.equal(opts.redirect,"error");
  for(const response of [new Response("invalid"),new Response(" ".repeat(1048577)),new Response(null,{status:404})]){
    fetch.mock.mockImplementation(async()=>response);
    assert.equal(await McpOrigin.load(),null);
  }
  fetch.mock.mockImplementation(async()=>{throw Error("offline")});
  assert.equal(await McpOrigin.load(),null);
});
