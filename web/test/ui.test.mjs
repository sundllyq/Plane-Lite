// 界面的自动测试：用本机的 Chrome 打开真的网页，数据走真的核心库。运行：npm --prefix web test
// 每组用自己的临时数据目录和预览服务，互不影响，所以同时跑；跑完自己清理。
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { after, before, describe, it } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';
import { isDeepStrictEqual } from 'node:util';
import { chromium } from 'playwright-core';

const ROOT = join(import.meta.dirname, '../..');
const BUILT = join(process.env.CARGO_TARGET_DIR ?? join(ROOT, 'target'), 'debug');
const { CLAUDECODE: _, ...ENV } = process.env; // 默认算本人写的

/** 只用假的 lark-cli。少了这一行会连上本人真的飞书 */
const FAKE = { PL_LARK: join(BUILT, 'examples/fake_lark') };

const FIRST = '月度最大需量的动态阈值寻优', FIX = '修复防逆流约束导致的求解不可行', PCS = '给 PCS 心跳超时加上重连', LIMIT = '功率斜率限制改成按站点配置';
const NOTE = `把当月已出现的最高需量 \`P_md_hist\` 和**预测负荷**放进目标函数。

- [x] 历史数据
- [ ] 现场数据

| 口径 | 结果 |
| --- | --- |
| 固定 | 通过 |

<img src=x onerror=alert(1)> https://example.com/a`;

/** 离今天几天的日期，按本机时区 */
function day(n) {
  const d = new Date();
  d.setDate(d.getDate() + n);
  return d.toLocaleDateString('sv');
}

/** 照原型的内容造一份数据 */
function seed(pl, agent) {
  pl('project', 'add', '排程引擎');
  pl('project', 'keys', '排程引擎', '排程,需量,回测,求解,约束,电价,CVaR');
  pl('project', 'add', '边缘网关');
  pl('project', 'keys', '边缘网关', '网关,PCS,SOC,Modbus');
  pl('add', FIRST, '--due', day(-1)); // #1
  pl('set', '1', '--state', '在做', '--note', NOTE);
  for (const step of ['核对切换边界', '校准惩罚项', '断连兜底联调']) pl('step', '1', step);
  agent('log', '1', '边界已经写进 `md_constraints.py`，单测通过。');
  pl('add', FIX, '--due', day(0)); // #2
  pl('add', PCS, '--due', day(2)); // #3
  pl('add', LIMIT, '--due', day(5), '--project', '排程引擎'); // #4
  pl('set', '4', '--wait', '2');
  for (const text of ['回测报告能不能自动附上结论', '周报换个写法，先写结论', '约体检']) pl('add', text); // #5–7
  pl('add', '@陈工 给出 10 月高负荷园区的回测结果', '--due', day(-1)); // #8
  pl('add', '@周工 核对 SOC 上送的小数位缩放', '--due', day(1)); // #9
  pl('add', '清理旧的固定分时电价脚本'); // #10
  pl('add', '压缩离线 72 小时的本地遥测缓存', '--project', '边缘网关'); // #11
  pl('done', '10');
  pl('done', '11');
}

/** 一直读到符合为止，最多等 5 秒 */
async function until(read, want, name) {
  const end = Date.now() + 5000;
  let got;
  do {
    got = await read();
    if (isDeepStrictEqual(got, want)) return;
    await sleep(20);
  } while (Date.now() < end);
  assert.deepEqual(got, want, ...(name ? [name] : []));
}

/** 准备好数据、预览服务和页面；t 结束时全部收拾掉 */
async function start(t, browser) {
  const dir = mkdtempSync(join(tmpdir(), 'plane-ui-'));
  const run = (env) => (...args) => execFileSync(join(BUILT, 'pl'), args, { env: { ...ENV, PL_DATA: dir, ...env }, encoding: 'utf8' });
  const pl = run({}), agent = run({ CLAUDECODE: '1' });
  const contexts = [];
  let server;
  t.after(async () => {
    await Promise.all(contexts.map((c) => c.close()));
    if (server && server.exitCode === null) {
      const gone = new Promise((r) => server.once('exit', r));
      server.kill();
      await gone;
    }
    rmSync(dir, { recursive: true, force: true });
  });
  seed(pl, agent);
  server = spawn(join(BUILT, 'examples/dev_server'), { cwd: ROOT, env: { ...ENV, PL_DATA: dir, PORT: '0' }, stdio: ['ignore', 'pipe', 'inherit'] });
  const url = await new Promise((ok, no) => {
    createInterface({ input: server.stdout }).once('line', ok);
    server.once('error', no);
    server.once('exit', (code) => no(new Error(`预览服务没起来，退出码 ${code}`)));
  });

  const errors = [];
  const open = async (options = {}) => {
    const context = await browser.newContext({ viewport: { width: 1120, height: 820 }, ...options });
    contexts.push(context);
    const p = await context.newPage();
    p.setDefaultTimeout(5000);
    p.on('pageerror', (e) => errors.push(e.message));
    p.on('console', (m) => { if (m.type() === 'error' && !m.location().url.includes('favicon')) errors.push(m.text()); });
    await p.goto(url);
    await p.waitForSelector('[data-capture]');
    return p;
  };

  // 前面一步没过，后面的就跳过，免得报一串跟着错的
  let broken = false;
  const step = (name, f) => t.test(name, { skip: broken && '前面有一步没过' }, async () => {
    broken = true;
    await f();
    broken = false;
  });
  /** 用假的飞书同步，dir 不同就是另一台 Mac */
  const mac = (name, trouble = '') => run({ ...FAKE, FAKE_LARK: join(dir, 'feishu.json'), FAKE_LARK_TROUBLE: trouble, ...(name && { PL_DATA: join(dir, name) }) });
  return { open, step, agent, errors, mac };
}

/** 页面上常用的读法和操作 */
function on(p) {
  const texts = (sel) => p.$$eval(sel, (all) => all.map((e) => e.textContent));
  const ui = {
    texts,
    mine: () => texts('[data-col=mine] .title'),
    theirs: () => texts('[data-col=given] .title'),
    chips: () => texts('.chips button'),
    draft: () => p.inputValue('[data-capture]'),
    cards: () => p.locator('.card').count(),
    row: (text) => p.locator('.thing', { hasText: text }).first(),
    /** 底部的提示 */
    says: (want) => until(async () => (await texts('.hud .cut'))[0], want, '底部的提示'),
    menu: (label) => p.locator('.menu button', { hasText: label }).click(),
    /** 从一行拖到另一处，返回拖动时看到几条线 */
    drag: async (from, to, { dx = 80, dy }) => {
      const a = await from.boundingBox(), b = await to.boundingBox();
      await p.mouse.move(a.x + 80, a.y + 20);
      await p.mouse.down();
      await p.mouse.move(a.x + 100, a.y + 30, { steps: 3 });
      await p.mouse.move(b.x + dx, b.y + dy, { steps: 6 });
      await p.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
      const lines = await p.locator('.line').count();
      await p.mouse.up();
      return lines;
    },
  };
  return ui;
}

describe('界面', { concurrency: 3 }, () => {
  let browser;
  before(async () => { browser = await chromium.launch({ channel: 'chrome' }); });
  after(() => browser?.close());

  it('清单', async (t) => {
    const { open, step, agent, errors } = await start(t, browser);
    const p = await open(), ui = on(p);

    await step('打开就能打字，先后正确', async () => {
      await until(() => p.evaluate(() => document.activeElement.dataset.capture), '1');
      assert.deepEqual((await ui.mine()).slice(0, 4), [FIRST, FIX, PCS, LIMIT]);
      assert.deepEqual(await ui.texts('.ask'), ['1 件该问了']);
    });
    await step('边打字边认，点掉的不算', async () => {
      await p.keyboard.type('明天问一下网关日志');
      await until(ui.chips, ['明天', '边缘网关']);
      await p.click('.chips button:first-child');
      await until(ui.chips, ['边缘网关']);
      await p.keyboard.press('Enter');
      await ui.says('记下了，排在第 8');
      assert.equal((await ui.mine()).at(-1), '明天问一下网关日志');
    });
    await step('点提示里的撤销', async () => {
      await p.click('.hud .link');
      await ui.says('已撤销');
      assert.equal((await ui.mine()).length, 7);
    });
    await step('用 @ 名单交给别人', async () => {
      await p.click('[data-capture]');
      await p.keyboard.type('@');
      await p.waitForSelector('.picks');
      await p.keyboard.press('ArrowDown');
      await p.keyboard.press('Enter');
      await until(ui.draft, '@周工 ');
      await p.evaluate(() => new Promise(requestAnimationFrame));
      await p.keyboard.type('后天给样例');
      assert.equal(await ui.draft(), '@周工 后天给样例');
      await p.keyboard.press('Enter');
      await ui.says('记下了，在周工手里');
      assert.ok((await ui.theirs()).includes('给样例'));
    });
    await step('做完后先留在原位，再收起', async () => {
      await ui.row(FIX).locator('.check').click();
      await ui.says(`做完了，“${LIMIT}”可以开始了`);
      assert.equal((await ui.mine())[1], FIX);
      assert.equal(await ui.row(FIX).locator('.ball.done').count(), 1);
      await until(async () => (await ui.mine()).includes(FIX), false);
    });
    await step('⌘Z 撤销，回到原位', async () => {
      await p.evaluate(() => document.activeElement.blur());
      await p.keyboard.press('Meta+z');
      await ui.says('已撤销');
      assert.equal((await ui.mine())[1], FIX);
    });
    await step('拖动改先后', async () => {
      assert.equal(await ui.drag(ui.row('约体检'), ui.row(PCS), { dy: 5 }), 1, '蓝线');
      await ui.says('挪好了，重新排时不会动它');
      assert.equal((await ui.mine())[2], '约体检');
      assert.equal(await ui.cards(), 0, '拖动不能误点开');
    });
    await step('重新排时，挪过的不动', async () => {
      await p.click('.count .link');
      await ui.says('现在的顺序就合适');
      assert.equal((await ui.mine())[2], '约体检');
    });
    await step('拖给别人会问给谁，拖回来就是自己做', async () => {
      await ui.drag(ui.row('周报换个写法'), ui.row('陈工'), { dy: 30 });
      await until(() => ui.texts('.menu .cut'), ['陈工', '周工']);
      await ui.menu('陈工');
      await ui.says('在陈工手里');
      await ui.drag(ui.row('周报换个写法'), ui.row(FIX), { dy: 10 });
      await ui.says('自己做');
    });
    await step('拖到侧边栏的项目上', async () => {
      await ui.drag(ui.row('约体检'), p.locator('[data-side="2"]'), { dx: 20, dy: 10 });
      await ui.says('归到“边缘网关”');
    });
    await step('用键盘挪动，直接打字就是记', async () => {
      await p.focus('[data-capture]');
      await p.keyboard.press('ArrowDown');
      await p.keyboard.press('ArrowDown');
      await p.keyboard.press('Alt+ArrowUp');
      await ui.says('挪好了，重新排时不会动它');
      assert.equal((await ui.mine())[0], FIX);
      await until(() => p.evaluate(() => document.activeElement.dataset.row), '2');
      await p.keyboard.type('x');
      assert.equal(await ui.draft(), 'x');
    });
    await step('别处记的会自己出现，草稿不丢', async () => {
      agent('add', 'Agent 新记的一件');
      await until(async () => (await ui.mine()).includes('Agent 新记的一件'), true);
      assert.equal(await ui.draft(), 'x');
      await p.reload();
      await p.waitForSelector('[data-capture]');
      assert.equal(await ui.draft(), 'x');
    });
    await step('页面没有报错', () => assert.deepEqual(errors, []));
  });

  it('点开的卡片', async (t) => {
    const { open, step, agent, errors } = await start(t, browser);
    const p = await open(), ui = on(p);

    await step('备注排好版，里面的代码不执行', async () => {
      await ui.row(FIRST).locator('.main').click();
      await p.waitForSelector('.card');
      assert.deepEqual(await ui.texts('.note td'), ['固定', '通过']);
      assert.equal(await p.locator('.note img').count(), 0);
    });
    await step('步骤', async () => {
      await p.locator('.flip').first().click();
      await ui.says('做完一步');
      await p.fill('[aria-label=加一步]', '再来一步');
      await p.press('[aria-label=加一步]', 'Enter');
      await ui.says('加了一步');
      assert.equal(await p.locator('.flip').count(), 4);
      assert.equal(await p.inputValue('[aria-label=加一步]'), '');
    });
    await step('过程写明是谁记的', async () => {
      await p.fill('[aria-label=记下进展或结论]', '有结论了');
      await p.press('[aria-label=记下进展或结论]', 'Enter');
      await ui.says('记下了');
      assert.deepEqual((await ui.texts('.log .when')).map((s) => s.split('　')[0]), ['Claude', '我']);
    });
    await step('备注里粘贴截图', async () => {
      await p.click('text=改备注');
      await p.evaluate(async () => {
        const canvas = Object.assign(document.createElement('canvas'), { width: 40, height: 40 });
        canvas.getContext('2d').fillRect(0, 0, 40, 40);
        const png = await new Promise((r) => canvas.toBlob(r));
        const data = new DataTransfer();
        data.items.add(new File([png], 'a.png', { type: 'image/png' }));
        document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
      });
      // 备注最后一行是网址，图片要另起一行，不能和它连在一起
      await until(async () => /\/a\n!\[\]\(uploads\/[\w-]+\.png\)\n$/.test(await p.inputValue('.writing')), true, '图片另起一行');
      await p.keyboard.press('Meta+Enter');
      await ui.says('备注存好了');
      await until(() => p.$$eval('.note img', (all) => all.map((e) => e.naturalWidth)), [40], '图片能显示');
    });
    await step('改时间、在等、项目、进展和标题', async () => {
      const metas = p.locator('.meta');
      await metas.nth(0).click();
      await ui.menu('不定时间');
      await ui.says('不定时间了');
      await metas.nth(3).click();
      await ui.menu('约体检');
      await ui.says('标好了，它做完会告诉你');
      await metas.nth(1).click();
      await p.fill('.menu input', '家里');
      await p.press('.menu input', 'Enter');
      await ui.says('归到“家里”');
      assert.ok((await ui.texts('.side .cut')).includes('家里'));
      await p.click('.card .seg button:has-text("要做")');
      await ui.says('改成“要做”');
      await p.fill('.top textarea', '新标题');
      await p.press('.top textarea', 'Enter');
      await ui.says('改好了');
    });
    await step('点开时，别处写的过程也会出现', async () => {
      agent('log', '1', 'Agent 又写了一条');
      await until(async () => (await ui.texts('.log .note')).at(-1), 'Agent 又写了一条');
    });
    await step('Esc 收起，焦点回到这一行', async () => {
      await p.keyboard.press('Escape');
      await until(ui.cards, 0);
      await until(() => p.evaluate(() => document.activeElement.dataset.row), '1');
    });
    await step('项目改名和删除', async () => {
      const home = p.locator('[data-side="3"]');
      await home.click({ button: 'right' });
      await ui.menu('改名');
      await p.fill('.naming', '家');
      await p.press('.naming', 'Enter');
      await until(() => home.locator('.cut').textContent(), '家');
      await home.click();
      await until(() => p.textContent('h1'), '家');
      await home.click({ button: 'right' });
      await ui.menu('删除项目');
      await ui.says('删掉了“家”，里面的事还在');
      await until(() => p.textContent('h1'), '全部');
      assert.ok((await ui.mine()).includes('新标题'));
    });
    await step('页面没有报错', () => assert.deepEqual(errors, []));
  });

  it('同步的提示', async (t) => {
    const { open, step, errors, mac } = await start(t, browser);
    // 出错时退出码不为 0，这里只看界面
    const quiet = (pl, ...args) => { try { pl(...args); } catch { /* 断网时就是会失败 */ } };
    mac('')('sync', 'setup');
    mac('b')('sync', 'join', 'https://fake/base/bas1');
    const p = await open(), ui = on(p);

    await step('一切正常时什么也不说', async () => {
      assert.equal(await p.locator('.notice, .syncing').count(), 0);
    });
    await step('断网时，只在侧边栏底下轻轻说一句', async () => {
      await p.keyboard.type('断网时记的');
      await p.keyboard.press('Enter');
      quiet(mac('', 'network'), 'sync', '--auto');
      await until(() => ui.texts('.syncing'), ['连不上飞书，1 次改动等着传']);
      assert.equal(await p.locator('.notice').count(), 0);
    });
    await step('要本人处理的，写在清单上面；好了自己消失', async () => {
      mac('', 'expired')('sync');
      await until(async () => (await ui.texts('.notice p'))[0]?.startsWith('飞书登录过期了'), true);
      assert.equal(await p.locator('.syncing').count(), 0);
      mac('')('sync');
      await until(() => p.locator('.notice, .syncing').count(), 0);
    });
    await step('没合上的一直在，看过才清掉', async () => {
      mac('b')('sync');
      mac('b')('rm', '7');
      mac('b')('sync');
      mac('')('set', '7', '--note', '写了半天');
      mac('')('sync');
      await until(async () => (await ui.texts('.notice li')).length, 1);
      assert.match((await ui.texts('.notice li'))[0], /#7 已经在别的 Mac 上删掉了.*写了半天/s);
      await p.click('.notice .link');
      await until(() => p.locator('.notice').count(), 0);
      assert.equal(mac('')('sync').trim(), '没有新的改动');
    });
    await step('页面没有报错', () => assert.deepEqual(errors, []));
  });

  it('看板、深色和窄窗口', async (t) => {
    const { open, step, errors } = await start(t, browser);
    const p = await open(), ui = on(p);
    const column = (id) => () => ui.texts(`[data-col=${id}] .title`);

    await step('拖到另一列就换进展', async () => {
      await p.click('header .seg button:has-text("看板")');
      await p.waitForSelector('.board');
      await ui.drag(ui.row('约体检'), p.locator('[data-col=doing]'), { dx: 120, dy: 300 });
      await ui.says('移到“在做”');
      assert.deepEqual(await column('doing')(), [FIRST, '约体检']);
      await ui.drag(ui.row('约体检'), p.locator('[data-col=done]'), { dx: 120, dy: 300 });
      await ui.says('移到“做完”');
      assert.equal((await column('done')())[0], '约体检');
    });
    await step('撤销后回到原来的列', async () => {
      await p.click('.hud .link');
      await until(column('doing'), [FIRST, '约体检']);
    });
    await step('跟随系统的深色外观', async () => {
      const back = (page) => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
      assert.equal(await back(p), 'rgb(255, 255, 255)');
      assert.equal(await back(await open({ colorScheme: 'dark' })), 'rgb(30, 30, 32)');
    });
    await step('最窄的窗口里，长句子和标签都放得下', async () => {
      const narrow = await open({ viewport: { width: 720, height: 480 } });
      await narrow.fill('[data-capture]', '@陈工 明天给一份很长很长的回测口径说明文档给我看看');
      await until(on(narrow).chips, ['@陈工', '明天', '排程引擎']);
      const fits = await narrow.evaluate(() => {
        const box = document.querySelector('.capture').getBoundingClientRect(), last = document.querySelector('.chips button:last-child').getBoundingClientRect();
        return box.right <= innerWidth && last.right <= box.right && document.querySelector('[data-capture]').clientWidth >= 120;
      });
      assert.ok(fits);
    });
    await step('页面没有报错', () => assert.deepEqual(errors, []));
  });
});
