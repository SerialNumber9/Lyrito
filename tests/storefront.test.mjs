import test from 'node:test';
import assert from 'node:assert/strict';
import '../web/storefront.js';

test('ratings use only valid version feedback and soften small samples', () => {
  const score = (feedback_events, pass_rate) => Storefront.rating({feedback_events,pass_rate}).score;
  assert.equal(score(0,1),null);
  assert.equal(score(1,null),null);
  assert.equal(score(5,1),'3.8');
  assert.equal(score(5,0),'1.3');
  assert.equal(score(20,1),'4.5');

  const repo_url = 'https://github.com/team/tool';
  assert.deepEqual(Storefront.attribution({repo_url}),{owner:'team'});
  assert.deepEqual(Storefront.attribution({repo_url,author:{name:'Ada'}}),{author:'Ada'});
});

const item = (slug, category = slug, extra = {}) => ({
  slug, category, security_status: 'PASS', version_digest: 'v1', format_type: 'skill_md', security_tier:'S0-VERIFIED-CLEAN', ...extra
});
const rank = (items, options = {}) => Storefront.rank(items, {
  saved: new Set(), formats: ['skill_md'], seed: 'today', ...options
});

test('recommendations check the current version, review status and target', () => {
  const items = [item('ok'), item('blocked','risk',{security_status:'BLOCK'}),
    item('old','data',{needs_reverify:true}), item('mcp','misc',{format_type:'mcp_json'})];
  const result = rank(items,{saved:new Set(['blocked']),slots:{
    trending:items.map(i => item(i.slug)), hidden_gem:[item('ok','ok',{version_digest:'older'})]
  }});
  assert.deepEqual(result.picks,[items[0]]);
  assert.equal(result.rest.length,0);
  assert.equal(result.interests.size,0);
  assert.equal(result.reasons.get('ok'),'trending');
});

test('recommendations require a matching cleared tier and current authorization', () => {
  for (const security_tier of [undefined,'P0-MANIFEST-DOCS-ONLY','S3-WARN-REVIEW','S4-BLOCK-REJECT','S1-SCRIPT-LOW']) {
    const entry = item('bad','misc',{security_tier});
    assert.equal(rank([entry],{slots:{trending:[entry]}}).picks.length,0);
    assert.equal(Storefront.recommendable(entry),false);
  }
  assert.equal(Storefront.recommendable(item('ok'),{revoked:true}),false);
  assert.equal(Storefront.recommendable(item('ok'),{denied:true}),false);
});

test('daily picks are stable, varied and separate from the feed', () => {
  const items = [item('a'),item('b'),item('c'),item('d')];
  const options = {slots:{trending:items,hidden_gem:[items[0]]}};
  const result = rank(items,options);
  assert.deepEqual(rank(items,options),result);
  assert.equal(result.picks.length,2);
  assert.ok(result.picks.includes(items[0]));
  assert.equal(new Set([...result.picks,...result.rest]).size,4);
  assert.equal(result.rest.length,2);
});

test('saves promote related entries and shuffle retains the full selection', () => {
  const items = [item('saved','data'),item('other'),item('new','data')];
  assert.equal(rank(items,{saved:new Set(['saved'])}).picks[0].slug,'new');
  assert.equal(rank(items,{shuffle:true}).rest.length,3);
  assert.ok(Storefront.matches(items[0],'analyze'));
  assert.equal(rank([]).picks.length,0);
});

import '../web/daybook.js';

test('everyday recommendations cover all scenes without repeats and reflect bookmarks', () => {
  for (const en of [true,false]) {
    const all = Daybook.catalog(en);
    const opts = {en,saved:new Set([all[0].slug]),seed:'today',query:''};
    const {picks,rest} = Daybook.recommend(opts);
    assert.equal(new Set([...picks,...rest].map(i => i.slug)).size,all.length);
    assert.equal(picks[0].category,all[0].category);
    assert.notEqual(picks[0].slug,all[0].slug);
    assert.notEqual(picks[0].category,picks[1].category);
    for (const scene of Object.keys(Daybook.scenes)) {
      const group = Daybook.recommend({...opts,scene,shuffle:true});
      assert.ok(group.rest.length >= 3);
      assert.ok(group.rest.every(i => i.category === scene && i.label && i.description && i.example && i.question && i.followUp && i.summary && i.preview));
    }
    for (const query of en ? ['weekly report','trip','social post'] : ['小红书文案','旅行计划','周报','抖音']) {
      assert.ok(Daybook.recommend({...opts,query}).picks.length);
    }
  }
});


test('plain-language searches prioritize intent over daily recommendations', () => {
  for (const [query,slug] of [
    ['帮我写一份周报吧！','weekly'],['今天晚上吃啥？','food'],
    ['我想发小红书','post'],['ＰＰＴ','slides'],['WEEKLY report','weekly'],
    ['请帮我 写一份周报','weekly'],['PPT怎么做','slides'],
    ['帮我写一篇小红书标题','headline'],['我想写一段口播稿','voice'],
    ['帮我写个小红书，关于咖啡','post'],['can you help me plan a trip?','trip'],
    ['我想学英语','english'],['我要去杭州旅游','trip'],['顾客投诉该怎么回','reply'],
    ['顾客咨询包邮','inquiry'],['怎么给客户报价','inquiry'],['怎么回顾客的投诉','reply'],
    ['怎么回客户的差评','reply'],['回复评论区','comments'],['家长群里说了啥','group'],
    ['陪孩子读课文','reading'],['跟领导请假','leave'],
    ['开完会谁该干啥','meeting'],['上班想请一天假','leave'],['我要找工作','resume'],
    ['如何在小红书上取标题','headline'],['拍点什么好','ideas'],['拍抖音用的口播稿','voice'],
    ['家里还有鸡蛋能做啥','food'],['旅游要带什么','packing'],['这两个买哪个好','compare'],
    ['这个数学题怎么做','mistakes'],['整理一下老师发的消息','group'],['帮我练习说英文','english'],
    ['今天店不开门','notice'],['快递没到怎么回复','reply'],['顾客说太贵了','inquiry'],
    ['help me ask for time off','leave'],['school notice','group'],['summarize a meeting','meeting'],
    ['how to turn down a dinner invite','decline'],['packing list for a trip','packing']
  ]) {
    const {picks} = Daybook.recommend({query,saved:new Set([slug])});
    assert.equal(picks[0]?.slug,slug,query);
  }
  assert.equal(Daybook.recommend({query:'????'}).picks.length,0);
  assert.equal(Daybook.recommend({query:'如何使用stripe'}).picks.length,0);
  assert.equal(Daybook.recommend({query:'完全无关的词'}).picks.length,0);
  assert.equal(Daybook.recommend({query:'周报',scene:'life'}).picks.length,0);
});

test('related tasks are distinct, localized and exclude search matches', () => {
  for (const en of [false, true]) {
    const all = Daybook.catalog(en);
    for (const item of all) {
      const suggestions = Daybook.related([item], all);
      assert.equal(new Set(suggestions).size, 2);
      assert.ok(suggestions.every(other => other !== item && all.includes(other)));
      const pair = [item, suggestions[0]];
      assert.ok(Daybook.related(pair, all).every(other => !pair.includes(other)));
    }
    assert.deepEqual(Daybook.related(all, all), []);
    assert.deepEqual(Daybook.related([], all), []);
  }
});


test('mask likely contact details in copies without rewriting the surrounding text', () => {
  const input = '🍉报价１２元，联系＋８６ １３８ ００００ ００００或a.b+demo@example.org。证件11010119990101001X';
  assert.deepEqual(Daybook.redact(input), {
    count:3, value:'🍉报价１２元，联系[手机号]或[邮箱]。证件[身份证号]'
  });
  assert.equal(Daybook.redact('138-0000-0000', true).value, '[phone]');
  assert.equal(Daybook.redact('＋８６　１３８\u00a0００００—００００').value, '[手机号]');
  assert.equal(Daybook.redact('110101 19990101 001X', true).value, '[ID number]');
  assert.equal(Daybook.redact('110101-19990101-001X').value, '[身份证号]');
  assert.deepEqual(Daybook.redact('电话：＋86  138\t0000 - 0000，110101  19990101\t001X；abc@test.cn'), {
    count:3, value:'电话：[手机号]，[身份证号]；[邮箱]'
  });
  assert.equal(Daybook.redact('a@example.org\n13800000000\nb@example.org').value, '[邮箱]\n[手机号]\n[邮箱]');
  for (const safe of ['订单991380000000012', '2026-12-21', '售价138元', 'a'.repeat(100000)])
    assert.deepEqual(Daybook.redact(safe), {count:0, value:safe});
  for (const item of Daybook.catalog(false)) assert.equal(Daybook.redact(item.example).count, 0);
});

test('publisher follows pinned repo while author follows the exact digest', () => {
  const item = {repo_url:'https://github.com/team/project/tree/'+'a'.repeat(40)+'/tool',version_digest:'abc'};
  Storefront.upstream.push({...item,publisher:'team',author:'Ada'});
  assert.equal(Storefront.origin(item).author,'Ada');
  assert.deepEqual(Storefront.origin({...item,version_digest:'changed'}),{publisher:'team'});
  Storefront.upstream.pop();
});

test('reshuffle preserves every item and prioritizes unseen cards', () => {
  for (const size of [0, 1, 2, 13, 24, 159]) {
    const items = Array.from({length:size}, (_, i) => i);
    const seen = Math.min(size, 12);
    const next = Storefront.reshuffle(items, seen);
    assert.deepEqual(new Set(next), new Set(items));
    if (size > 1) assert.notEqual(next[0], items[0]);
    assert.ok(next.slice(0, size - seen).every(i => i >= seen));
  }
});

test('source labels require matching IDs, commit URL and digest, with independent official approval', () => {
  const url = repo => 'https://github.com/'+repo+'/tree/'+'a'.repeat(40)+'/skills/example';
  const repo_url = url('microsoft/skills'), version_digest = 'b'.repeat(64);
  const provenance = {url:repo_url, sha256:version_digest, approved:[1135891523,6154722,true],repository_id:1135891523, owner_id:6154722, official:true};
  const item = {repo_url, version_digest, provenance};
  assert.equal(Storefront.sourceLevel(item),'official');
  for (const change of [{repository_id:1},{owner_id:1},{url:url('another/skills')},{sha256:'c'.repeat(64)}])
    assert.equal(Storefront.sourceLevel({...item,provenance:{...provenance,...change}}),'unknown');
  assert.equal(Storefront.sourceLevel({...item,provenance:null}),'unknown');
  const personal = url('mattpocock/skills');
  assert.equal(Storefront.sourceLevel({...item,repo_url:personal,provenance:{
    ...provenance,url:personal,approved:[1148788086,28293365,false],repository_id:1148788086,owner_id:28293365}}),'verified');
});

test('public reviews are version specific and bounded', () => {
  const item = {slug:'x',version_digest:'a',feedback_events:20,pass_rate:1};
  Storefront.setRatings({'x:a':{score:4,count:1,weight:.25,comments:[null,{login:'x',stars:4,text:'ok'}]}});
  assert.equal(Storefront.rating(item).score,'4.0');
  assert.equal(Storefront.rating(item).comments.length,1);
  assert.equal(Storefront.rating({...item,version_digest:'b'}).score,null);
  Storefront.setRatings({'x:a':{score:6,count:1,weight:1}});
  assert.equal(Storefront.rating(item).score,null);
  Storefront.setRatings({});
});

import { readFileSync } from 'node:fs';
test('all security tiers have localized card labels', () => {
  const cases = JSON.parse(readFileSync(new URL('./security_tiers.json', import.meta.url)));
  for (const item of cases) for (const en of [false, true]) {
    const badge = Storefront.tierBadge({...item, script_review:item.risk ? {risk:item.risk} : null}, undefined, en);
    assert.equal(badge.tier, item.security_tier);
    assert.ok(badge.label.startsWith(item.security_tier.slice(0,2)));
  }
});

test("revision age, review scope and format checks stay independent", () => {
  const now=Date.parse("2026-12-26");
  const agents=[{name:"DSH",supported_formats:["mcp_json"]},{name:"Other",supported_formats:["skill_md"]}];
  const view=x=>Storefront.insights({format_type:"mcp_json",...x},agents,true,now);
  for(const date of [null,"bad","2026-02-30","2027-01-01"]) assert.match(view({last_commit_at:date}).stamp,/unknown/);
  const item=view({last_commit_at:"2026-01-02",needs_reverify:true,manifest_checks:["mcpServers"]});
  assert.match(item.stamp,/180 days/);
  assert.equal(item.facts[4][1],"DSH");
  assert.match(item.facts[2][1],/Recheck/);
  assert.match(item.check,/mcpServers/);
  assert.equal(view({}).check,"Not checked");
  assert.match(view({manifest_checks:[]}).check,/Basic fields/);
});
