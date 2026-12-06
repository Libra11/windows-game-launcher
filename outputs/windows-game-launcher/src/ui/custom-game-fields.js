import { el, metadata } from '../lib/dom.js';
import { field, browse } from './form-fields.js';

export function customGameFields(game, linkedFields, search, restoreSearch) {
  const toggle = el('label', 'setting-check');
  const enabled = el('input');
  enabled.type = 'checkbox';
  enabled.checked = !!game?.id && !game.appid && game.achievementPlatform?.platform === 'none';
  toggle.append(enabled, el('span', '', '自定义游戏（手动填写资料）'));

  const fields = el('fieldset', 'add-game-fields');
  const title = field('游戏名称', game?.title || '');
  title.input.required = true;
  title.input.maxLength = 100;
  const description = el('label', 'field');
  const summary = el('textarea');
  summary.rows = 3;
  summary.value = game?.id ? metadata(game).description || '' : '';
  description.append(el('span', '', '游戏简介（可选）'), summary);
  const cover = field('封面图片（可选）', '', '粘贴图片直链，或选择本地图片');
  browse(cover, ['png', 'jpg', 'jpeg', 'webp']);
  fields.append(title.wrapper, description, cover.wrapper);
  if (game?.id && metadata(game).localArtwork?.portrait) {
    fields.append(el('p', 'form-hint', '留空将保留当前封面。'));
  }
  function switchMode() {
    fields.hidden = fields.disabled = !enabled.checked;
    linkedFields.hidden = linkedFields.disabled = enabled.checked;
    if (enabled.checked) {
      if (!title.input.value.trim()) title.input.value = search.title;
      search.setLocalOnly(true);
    } else {
      restoreSearch();
    }
  }
  fields.hidden = fields.disabled = true;
  if (enabled.checked) switchMode();
  enabled.addEventListener('change', switchMode);
  return {
    toggle, fields,
    get enabled() { return enabled.checked; },
    get title() { return title.input.value.trim(); },
    get details() {
      return enabled.checked ? { description: summary.value.trim(), coverPath: cover.input.value.trim() } : null;
    },
  };
}
