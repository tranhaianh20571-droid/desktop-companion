(async () => {
  const invoke = (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke)
    || (window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke);
  const token = window.__PLUGIN_TOKEN__;
  const status = document.getElementById('status');
  const error = document.getElementById('error');
  const list = document.getElementById('list');
  const planOut = document.getElementById('planout');
  const state = { tasks: [], stats: { open: 0, done: 0, overdue: 0 } };

  const call = async (endpointId, params = {}) => {
    if (!invoke) throw new Error('invoke unavailable');
    return invoke('plugin_rpc', { token, method: 'sidecar.call', params: { endpointId, params } });
  };

  const report = async (phase, extra = {}) => {
    try {
      await fetch('/__p4_report', {
        method: 'POST',
        body: JSON.stringify({
          when: new Date().toISOString(),
          phase,
          tasks: state.tasks,
          stats: state.stats,
          ...extra,
        }),
      });
    } catch (_) { /* evidence only */ }
  };

  const showError = (message) => {
    error.textContent = message;
    error.hidden = false;
    status.textContent = '连接失败';
    status.classList.add('err');
  };

  const clearError = () => {
    error.hidden = true;
    status.classList.remove('err');
  };

  const render = () => {
    document.getElementById('stat-open').textContent = state.stats.open;
    document.getElementById('stat-done').textContent = state.stats.done;
    document.getElementById('stat-overdue').textContent = state.stats.overdue;
    list.textContent = '';
    if (!state.tasks.length) {
      const empty = document.createElement('div');
      empty.className = 'card muted';
      empty.textContent = '没有待办。';
      list.appendChild(empty);
      return;
    }
    for (const task of state.tasks) {
      const card = document.createElement('article');
      card.className = `card${task.overdue && task.status === 'open' ? ' overdue' : ''}${task.status === 'done' ? ' done' : ''}`;
      const title = document.createElement('h3');
      title.textContent = task.title;
      const meta = document.createElement('div');
      meta.className = 'meta';
      const source = document.createElement('span');
      source.className = 'tag';
      source.textContent = task.source;
      const deadline = document.createElement('span');
      deadline.className = `tag${task.overdue && task.status === 'open' ? ' overdue' : ''}`;
      deadline.textContent = task.deadline;
      const statusTag = document.createElement('span');
      statusTag.className = `tag${task.status === 'done' ? ' done' : ''}`;
      statusTag.textContent = task.status === 'done' ? '已完成' : '待处理';
      meta.append(source, deadline, statusTag);
      const actions = document.createElement('div');
      actions.className = 'actions';
      const toggle = document.createElement('button');
      toggle.type = 'button';
      toggle.dataset.id = String(task.id);
      toggle.dataset.action = task.status === 'done' ? 'reopen' : 'done';
      toggle.textContent = task.status === 'done' ? '恢复' : '标记完成';
      const remove = document.createElement('button');
      remove.type = 'button';
      remove.dataset.id = String(task.id);
      remove.dataset.action = 'delete';
      remove.textContent = '删除';
      actions.append(toggle, remove);
      card.append(title, meta, actions);
      list.appendChild(card);
    }
  };

  const load = async () => {
    try {
      clearError();
      const data = await call('tasks.list');
      state.tasks = Array.isArray(data.tasks) ? data.tasks : [];
      state.stats = data.stats || { open: 0, done: 0, overdue: 0 };
      render();
      status.textContent = '已连接 sidecar';
      await report('loaded');
    } catch (e) {
      showError(String(e));
      await report('load_error', { error: String(e) });
    }
  };

  list.addEventListener('click', async (event) => {
    const button = event.target.closest('button[data-action]');
    if (!button) return;
    button.disabled = true;
    try {
      await call('tasks.action', { id: button.dataset.id, action: button.dataset.action });
      await load();
    } catch (e) {
      showError(String(e));
    } finally {
      button.disabled = false;
    }
  });

  document.querySelectorAll('.tab').forEach((tab) => {
    tab.addEventListener('click', () => {
      document.querySelectorAll('.tab').forEach((item) => {
        const active = item === tab;
        item.classList.toggle('active', active);
        item.setAttribute('aria-selected', active ? 'true' : 'false');
      });
      document.getElementById('board').hidden = tab.dataset.tab !== 'board';
      document.getElementById('migration').hidden = tab.dataset.tab !== 'migration';
    });
  });

  document.getElementById('plan').addEventListener('click', async () => {
    try {
      const plan = await call('migration.plan');
      planOut.textContent = JSON.stringify(plan, null, 2);
      await report('migration_plan', { plan });
    } catch (e) {
      showError(String(e));
    }
  });

  document.getElementById('dry').addEventListener('click', async () => {
    try {
      const dry = await call('migration.dry-run');
      planOut.textContent = JSON.stringify(dry, null, 2);
      await report('migration_dry_run', { dry });
    } catch (e) {
      showError(String(e));
    }
  });

  await load();
})();
