import { customGameFields } from './custom-game-fields.js';
import { el } from '../lib/dom.js';
import { command } from '../lib/bridge.js';
import { modal, closeModal } from './modal.js';
import { submit } from './form-fields.js';
import { localLaunchFields } from './local-launch-fields.js';
import { gamePlatformPicker } from './game-platform-picker.js';
import { steamGameSearch } from './steam-game-search.js';

export function addDialog(actions, candidate) {
  const form = el('form', 'form');
  const controls = el('fieldset', 'add-game-fields');
  const search = steamGameSearch(candidate);
  const paths = localLaunchFields(candidate);
  const platform = gamePlatformPicker(paths.exe);
  search.element.addEventListener('change', () => platform.setGame(search.appid, search.title));
  const localLabel = el('label', 'setting-check steam-search-local');
  const localOnly = el('input'); localOnly.type = 'checkbox';
  localLabel.append(localOnly, el('span', '', '跳过 Steam 资料关联（不获取 Steam 成就）'));
  localOnly.addEventListener('change', () => search.setLocalOnly(localOnly.checked));
  const linked = el('fieldset', 'add-game-fields');
  linked.append(platform.element, search.element, localLabel,
    el('p', 'form-hint', '勾选后不获取 Steam 封面、简介和成就资料；Xbox 成就仍可在上方单独关联。'));
  const custom = customGameFields(candidate, linked, search, () => search.setLocalOnly(localOnly.checked));
  controls.append(custom.toggle, paths.element, custom.fields, linked);
  form.append(controls);
  const dialog = modal('添加本地游戏', '选择游戏程序，可以关联平台或手动填写游戏资料。', form);
  dialog.classList.add('add-game-modal');
  dialog.addEventListener('close', () => { paths.dispose(); search.dispose(); platform.dispose(); }, { once: true });
  submit(form, '添加到游戏库', async () => {
    controls.disabled = true;
    try {
      await paths.ready();
      const selectedPlatform = custom.enabled ? 'none' : platform.value;
      const appid = custom.enabled || localOnly.checked ? '' : search.appid;
      if (!custom.enabled && !localOnly.checked && !appid) throw new Error('请先选择正确的 Steam 游戏，或勾选“跳过 Steam 资料关联”。');
      if (!selectedPlatform) throw new Error('请确认成就平台；无法识别时可暂不关联。');
      if (!custom.enabled) await platform.validate(appid, search.title);
      const game = await actions.run('import_local', { exePath: paths.exe.value.trim(), launcherPath:paths.launcherPath, title: custom.enabled ? custom.title : search.title, appid, customDetails: custom.details, achievementPlatform: selectedPlatform, publicAchievementUrl: custom.enabled ? '' : platform.publicSource, steamIdentityConfirmed: platform.identityConfirmed });
      let syncError = '';
      if (appid || selectedPlatform === 'xbox') {
        try { await command('sync_game', { gameId: game.id }); }
        catch (error) { syncError = String(error); }
      }
      await closeModal(dialog);
      await actions.added(game, selectedPlatform !== 'none');
      if (syncError) actions.toast(`游戏已添加，资料暂未同步：${syncError}；可稍后点击“更新资料”。`, true);
    } finally { controls.disabled = false; }
  });
  if (candidate) paths.exe.dispatchEvent(new Event('change', { bubbles:true }));
  return dialog;
}
