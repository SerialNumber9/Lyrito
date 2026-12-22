import test from 'node:test';
import assert from 'node:assert/strict';
import '../web/upstream.js';
const examples=globalThis.installExamples;

test('prioritizes selected host and keeps multi-step instructions together',()=>{
  const md=['# Install','## Claude','~~~sh','claude plugin install sample@test','~~~','## Codex','```bash','$ codex plugin marketplace add owner/repo','$ codex plugin add sample@test','```'].join('\n');
  assert.equal(examples(md,'codex')[0].command,'codex plugin marketplace add owner/repo\ncodex plugin add sample@test');
  assert.equal(examples(md,'claude_code')[0].title,'Claude');
});
test('inline quick starts, duplicate commands, unsafe display controls and incomplete fences',()=>{
  assert.deepEqual(examples('## 快速安装\n`npx skills add owner/repo`\n`npx skills add owner/repo`\n`npm install a\u202eb`\n```sh\nnpm install unfinished','').map(x=>x.command),['npx skills add owner/repo']);
  assert.equal(examples('## Development\n`npm install dev-only`','').length,0);
});
