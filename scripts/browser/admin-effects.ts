import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {chromium, expect as baseExpect} from '@playwright/test';
import {startFixture, bundle} from './fixture.ts';
import {waitForApp} from './bundle.ts';

const expect = baseExpect.configure({timeout: 10000});

async function run() {
  const fixture = await startFixture();
  let browser;
  let context;
  let page;
  const errors = [];
  const artifacts = path.join(import.meta.dirname, 'artifacts');
  try {
    browser = await chromium.launch({headless: true});
    context = await browser.newContext({viewport: {width: 1440, height: 1100}});
    await context.tracing.start({screenshots: true, snapshots: true});
    page = await context.newPage();
    page.on('pageerror', error => errors.push(String(error)));
    await page.goto(fixture.url);
    await waitForApp(page, bundle);
    await expect(page.getByRole('button', {name: '全局配置', exact: true})).toBeVisible();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    console.log('PASS: compiled admin WASM starts in Chromium');

    await page.getByTestId('nav-effects').click();
    await page.getByTestId('effect-create').click();
    await expect(page.getByTestId('effect-save')).toBeDisabled();
    await page.getByTestId('effect-code').fill('browser_attack_drop');
    // 时机单选是 hikari RadioGroup：input 是 0 尺寸的视觉隐藏元素（.hk-radio-input），
  // 点它点不动——用户点的是标签，所以按标签文案点（没有 per-option testid）。
  await page.getByText('命中后（威力大于 0 的伤害技）', { exact: true }).click();
    await page.getByTestId('effect-stat').selectOption('atk');
    await page.getByTestId('effect-stages').fill('-1');
    await page.getByTestId('effect-target').selectOption('opponent');
    await page.getByTestId('effect-description').fill('命中后降低攻击');
    fixture.state.failNext = 'insert::effect_data';
    await page.getByTestId('effect-save').click();
    await expect(page.getByTestId('effect-error')).toContainText('模拟保存失败');
    await expect(page.getByTestId('effect-code')).toHaveValue('browser_attack_drop');
    await page.getByTestId('effect-save').click();
    await expect(page.getByTestId('effect-row-1')).toContainText('browser_attack_drop');
    assert.deepEqual(fixture.state.effects[0].hooks, ['on_hit']);
    assert.deepEqual(fixture.state.effects[0].params,
      {code: 'stages_boost', stat: 'atk', stages: -1, target: 'opponent'});
    console.log('PASS: effect creation, typed parameters and failed-save retry');

    await page.getByTestId('effect-edit-1').click();
    await expect(page.getByTestId('effect-stages')).toHaveValue('-1');
    await expect(page.getByTestId('effect-target')).toHaveValue('opponent');
    await page.getByTestId('effect-type').selectOption('status_inflict');
    await page.getByTestId('effect-status').selectOption('burn');
    await page.getByTestId('effect-chance').fill('256');
    await expect(page.getByTestId('effect-save')).toBeDisabled();
    await page.getByTestId('effect-chance').fill('');
    await expect(page.getByTestId('effect-save')).toBeDisabled();
    await page.getByTestId('effect-chance').fill('30');
    await page.getByTestId('effect-save').click();
    await expect(page.getByTestId('effect-save')).toHaveCount(0);
    assert.deepEqual(fixture.state.effects[0].params,
      {code: 'status_inflict', status: 'burn', chance: 30});
    await page.getByTestId('effect-refresh').click();
    await expect(page.getByTestId('effect-row-1')).toContainText('browser_attack_drop');
    await page.getByTestId('effect-edit-1').click();
    await expect(page.getByTestId('effect-type')).toHaveValue('status_inflict');
    await expect(page.getByTestId('effect-status')).toHaveValue('burn');
    await expect(page.getByTestId('effect-chance')).toHaveValue('30');
    await page.getByTestId('effect-cancel').click();
    console.log('PASS: effect editing and list refresh');

    await page.getByRole('button', {name: '技能数据', exact: true}).click();
    await page.getByTestId('skill-edit-1').click();
    await page.getByTestId('skill-effect-id').selectOption('1');
    fixture.state.failNext = 'set::skill_type';
    await page.getByTestId('skill-save').click();
    await expect.poll(() => fixture.state.failNext).toBe(null);
    await expect(page.getByTestId('skill-save')).toBeEnabled();
    await expect(page.getByTestId('skill-effect-id')).toHaveValue('1');
    assert.equal(fixture.state.skills[0].effect_id, 0);
    await page.getByTestId('skill-save').click();
    await expect(page.getByTestId('skill-save')).toHaveCount(0);
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    assert.equal(fixture.state.skills[0].effect_id, 1);
    await page.getByTestId('skill-edit-1').click();
    await expect(page.getByTestId('skill-effect-id')).toHaveValue('1');
    await page.getByPlaceholder('技能名称', {exact: true}).fill('保留效果的技能');
    await page.getByTestId('skill-save').click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await expect.poll(() => fixture.state.skills[0].name).toBe('保留效果的技能');
    assert.equal(fixture.state.skills[0].effect_id, 1);
    // Reload the entire application: the binding must survive API deserialization.
    await page.reload();
    await waitForApp(page, bundle);
    await page.getByRole('button', {name: '技能数据', exact: true}).click();
    await page.getByTestId('skill-edit-1').click();
    await expect(page.getByTestId('skill-effect-id')).toHaveValue('1');
    await page.getByTestId('skill-save').click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    console.log('PASS: skill binding survives save, rename and full-page reload');

    fixture.state.failNext = 'list::effect_data';
    await page.getByTestId('skill-edit-1').click();
    await expect(page.getByTestId('skill-effect-load-error')).toContainText('模拟保存失败');
    await expect(page.getByTestId('skill-effect-id')).toHaveValue('1');
    await page.getByPlaceholder('技能名称', {exact: true}).fill('加载失败仍保留绑定');
    await page.getByTestId('skill-save').click();
    await expect(page.getByTestId('skill-save')).toHaveCount(0);
    assert.equal(fixture.state.skills[0].effect_id, 1);
    console.log('PASS: failed effect-list loading preserves an existing binding');

    await page.getByTestId('nav-effects').click();
    await page.getByTestId('effect-delete-1').click();
    await page.getByTestId('effect-confirm-delete').click();
    await expect(page.getByTestId('effect-delete-error')).toContainText('该效果仍被技能引用，不能删除');
    assert.equal(fixture.state.effects.length, 1);
    // Close the failed delete dialog if it remains open, preserving recoverability.
    if (await page.getByTestId('effect-cancel').count()) await page.getByTestId('effect-cancel').click();
    await page.getByRole('button', {name: '技能数据', exact: true}).click();
    await page.getByTestId('skill-edit-1').click();
    await page.getByTestId('skill-effect-unbind').click();
    await page.getByTestId('skill-save').click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await expect.poll(() => fixture.state.skills[0].effect_id).toBe(0);
    await page.getByTestId('nav-effects').click();
    await page.getByTestId('effect-delete-1').click();
    await page.getByTestId('effect-confirm-delete').click();
    await expect(page.getByTestId('effect-row-1')).toHaveCount(0);
    assert.equal(fixture.state.effects.length, 0);
    console.log('PASS: referenced-delete error, explicit unbind and effect deletion');

    // 效果表是整页滚动区：卡片按宿主滚动区的约定包两层，轨道挂在卡片末尾、
    // 原生条藏起来。种一批行把表撑出滚动，核对轨道 / 滑块与操作列的留隙。
    for (let id = 2; id <= 24; id += 1) {
      fixture.state.effects.push({_TYPE: 'effect_data', id, code: `scroll_effect_${id}`,
        description: `滚动测试 ${id}`, hooks: ['on_after_move'],
        params: {code: 'stages_boost', stat: 'atk', stages: 1, target: 'self'}});
    }
    await page.getByTestId('effect-refresh').click();
    await expect(page.getByTestId('effect-row-24')).toBeVisible();
    const scroller = page.locator('.data-table-card__scroll');
    await expect(scroller).toHaveAttribute('data-hk-scroll-viewport', 'true');
    await expect(page.locator('.data-table-card')).toHaveAttribute('data-hk-scroll', 'true');
    const overlay = await page.evaluate(() => {
      const card = document.querySelector('.data-table-card');
      const scroll = card.querySelector('.data-table-card__scroll');
      // 双轴登记（data-hk-scroll-axis="both"）：一根竖轨、一根横轨，都排在
      // vdom 的最后一个子节点之后。
      const tracks = [...card.children].filter(el => el.classList.contains('hk-scrollbar-track'));
      const vertical = tracks.find(el => !el.hasAttribute('data-axis'));
      const horizontal = tracks.find(el => el.getAttribute('data-axis') === 'horizontal');
      const thumb = vertical && vertical.querySelector('.hk-scrollbar-thumb');
      const viewportIndex = [...card.children].indexOf(scroll);
      return {
        nativeHidden: getComputedStyle(scroll).scrollbarWidth === 'none',
        axes: tracks.map(el => el.getAttribute('data-axis') ?? 'vertical').sort(),
        tracksAfterViewport: tracks.every(el => [...card.children].indexOf(el) > viewportIndex),
        trackShown: !!vertical && getComputedStyle(vertical).display !== 'none' && vertical.getBoundingClientRect().height > 0,
        thumbShown: !!thumb && thumb.getBoundingClientRect().height > 0,
        hostPosition: getComputedStyle(card).position,
        scrollable: scroll.scrollHeight > scroll.clientHeight,
      };
    });
    assert.deepEqual(overlay, {nativeHidden: true, axes: ['horizontal', 'vertical'],
      tracksAfterViewport: true, trackShown: true, thumbShown: true,
      hostPosition: 'relative', scrollable: true});
    // 滚一下：滚动位置真的动了，轨道亮一下（is-scrolling）。
    await scroller.hover();
    await page.mouse.wheel(0, 160);
    await expect.poll(() => scroller.evaluate(el => el.scrollTop)).toBeGreaterThan(0);
    // 双轴：竖轨与横轨一起亮（都挂在卡片末尾）。
    await expect(page.locator('.data-table-card > .hk-scrollbar-track.is-scrolling')).toHaveCount(2);
    // 滚回顶部再量各列（让第一行回到视口内）。
    await scroller.evaluate(el => { el.scrollTop = 0; });
    // 「操作」列留出空隙：两个按钮排在同一行，删除按钮右边离操作列右缘至少
    // 留 12px——轨道贴着卡片右缘，不能压在按钮上（用户报的截断）。
    // 效果 #1 在上一节已删掉，种子行从 #2 起。
    for (const row of [2, 3, 24]) {
      const cell = page.getByTestId(`effect-row-${row}`).locator('td.admin-table-actions-cell');
      const edit = page.getByTestId(`effect-edit-${row}`);
      const remove = page.getByTestId(`effect-delete-${row}`);
      const [cellBox, editBox, removeBox] = await Promise.all([cell.boundingBox(), edit.boundingBox(), remove.boundingBox()]);
      assert.ok(Math.abs(editBox.y - removeBox.y) <= 1, '操作按钮在同一行');
      assert.ok(editBox.x + editBox.width <= removeBox.x, '编辑在删除左侧、留有空隙');
      assert.ok(removeBox.x + removeBox.width <= cellBox.x + cellBox.width - 12,
        `删除按钮离操作列右缘留隙：${removeBox.x + removeBox.width} vs ${cellBox.x + cellBox.width}`);
    }
    const header = page.locator('th.admin-table-actions-cell');
    await expect(header).toHaveText('操作');
    const headerBox = await header.boundingBox();
    const firstCell = await page.getByTestId('effect-row-2').locator('td.admin-table-actions-cell').boundingBox();
    assert.ok(Math.abs((headerBox.x + headerBox.width) - (firstCell.x + firstCell.width)) <= 1, '表头与操作列对齐');
    // 收尾：把种子行清掉，后面的断言回到原样。
    fixture.state.effects.splice(1);
    await page.getByTestId('effect-refresh').click();
    await expect(page.getByTestId('effect-row-24')).toHaveCount(0);
    console.log('PASS: effects table scrolls on the overlay scrollbar and pads its action column');

    assert.deepEqual(fixture.state.unexpected, [], 'No unexpected fixture requests');
    assert.deepEqual(errors, [], 'No uncaught browser errors');
    await context.tracing.stop();
  } catch (error) {
    await fs.mkdir(artifacts, {recursive: true});
    if (page) await page.screenshot({path: path.join(artifacts, 'failure.png'), fullPage: true}).catch(() => {});
    if (context) await context.tracing.stop({path: path.join(artifacts, 'trace.zip')}).catch(() => {});
    await fs.writeFile(path.join(artifacts, 'failure.json'), JSON.stringify({
      error: String(error), errors, unexpected: fixture.state.unexpected,
      requests: fixture.state.requests,
    }, null, 2));
    throw error;
  } finally {
    if (browser) await browser.close();
    await fixture.close();
  }
}

run().catch(error => { console.error(error); process.exitCode = 1; });
