function installExamples(markdown, agent) {
  const agents = {codex:/\bcodex\b/i, claude_code:/\bclaude\b/i, cursor:/\bcursor\b/i,
    gemini_cli:/\bgemini\b/i, github_copilot:/\bcopilot\b/i, windsurf:/\bwindsurf\b/i};
  const headings = [], found = new Map();
  let fence = "", buffer = [], usable = false;
  function collect(block) {
    const section = headings.join(" ");
    if (/\b(?:uninstall|development|contributing|removal|testing)\b|卸载|开发环境|参与贡献/i.test(section)) return;
    const install = /install|quick\s*start|getting started|setup|安装|快速开始|快速上手/i.test(section);
    const lines = block.trim().split("\n").map(s=>s.replace(/^\s*\$ /,""));
    const command = lines.join("\n");
    if (!command || command.length > 2000 || /[\x00-\x08\x0b-\x1f\x7f\u200b-\u200f\u202a-\u202e\u2066-\u2069]/.test(command)) return;
    if (!/^(?:npx |uvx |bunx |pnpm |yarn |npm |pip3? |brew |docker |git clone |go install |cargo install |(?:claude|codex|copilot|gemini|cursor) (?:plugin|mcp|extensions) |\/(?:plugin|extensions) )/i.test(command)) return;
    if (!install && !/\b(?:install|add|link)\b/i.test(lines[0])) return;
    if (/\b(?:uninstall|remove|unlink)\b/i.test(lines[0])) return;
    const targets = Object.keys(agents).filter(k=>agents[k].test(section+" "+command));
    if (!found.has(command)) found.set(command,{command,title:headings.filter(Boolean).at(-1),rank:targets.includes(agent)?0:targets.length?2:1});
  }
  for (const line of markdown.replace(/\r\n/g,"\n").split("\n")) {
    if (fence) {
      if (line.trim()===fence) {
        if (usable) collect(buffer.join("\n"));
        fence="";
      } else buffer.push(line);
      continue;
    }
    const start=line.match(/^\s*(`{3,}|~{3,})(.*)$/);
    if(start){fence=start[1];buffer=[];usable=/^(bash|shell|sh|console|zsh|powershell|pwsh|cmd|text|terminal)?$/i.test(start[2].trim());continue}
    const heading=line.match(/^(#{1,6})\s+(.+)/);
    if(heading){headings.length=heading[1].length;headings[headings.length-1]=heading[2]}
    else for(const m of line.matchAll(/`([^`]+)`/g)) collect(m[1]);
  }
  return [...found.values()].sort((a,b)=>a.rank-b.rank).slice(0,6);
}
globalThis.installExamples=installExamples;
