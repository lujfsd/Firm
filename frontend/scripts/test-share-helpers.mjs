import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import ts from 'typescript';

const source = readFileSync(new URL('../src/share.ts', import.meta.url), 'utf8');
const { outputText } = ts.transpileModule(source, {
  compilerOptions: {
    module: ts.ModuleKind.ES2022,
    target: ts.ScriptTarget.ES2022,
  },
});
const share = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString('base64')}`);

function setNavigator(value) {
  Object.defineProperty(globalThis, 'navigator', {
    value,
    configurable: true,
  });
}

function setDocument(value) {
  Object.defineProperty(globalThis, 'document', {
    value,
    configurable: true,
  });
}

let execCommandCalled = false;
setNavigator({
  clipboard: {
    writeText: async () => {
      throw new Error('Write permission denied');
    },
  },
  userAgent: 'Mobile Safari',
});
setDocument({
  body: {
    appendChild() {},
  },
  createElement() {
    return {
      value: '',
      style: {},
      setAttribute() {},
      select() {},
      remove() {},
    };
  },
  execCommand(command) {
    execCommandCalled = command === 'copy';
    return true;
  },
});

assert.equal(await share.copyText('https://firm.tianfu-lider.top/ideas/1'), 'copied');
assert.equal(execCommandCalled, true);

setNavigator({
  share: async () => {
    throw new Error("Failed to execute 'share' on 'Navigator': Must be handling a user gesture to perform a share request.");
  },
  clipboard: {
    writeText: async () => {
      throw new Error('Write permission denied');
    },
  },
  userAgent: 'Mobile Safari',
});
setDocument({
  body: {
    appendChild() {},
  },
  createElement() {
    return {
      value: '',
      style: {},
      setAttribute() {},
      select() {},
      remove() {},
    };
  },
  execCommand() {
    return false;
  },
});

const message = await share.shareIdea(
  { id: 12, content: '这个想法需要被分享出去' },
  'https://firm.tianfu-lider.top',
);
assert.deepEqual(message, {
  status: 'manual',
  url: 'https://firm.tianfu-lider.top/ideas/12',
  message: '复制受限，请手动复制链接。',
});

const manualResult = await share.shareIdea(
  { id: 15, content: '站内分享卡片应该展示这条想法' },
  'https://firm.tianfu-lider.top',
);
assert.deepEqual(manualResult, {
  status: 'manual',
  url: 'https://firm.tianfu-lider.top/ideas/15',
  message: '复制受限，请手动复制链接。',
});
