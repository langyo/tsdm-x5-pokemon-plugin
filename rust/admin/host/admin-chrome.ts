// 后台宿主侧的 hikari chrome：覆盖式滚动条 + 窗口进出场。
//
// hikari 的 Rust 镜像只渲染 DOM。两样东西它的组件头注明说是留给宿主的：
//
//   1. 覆盖式滚动条。hikari 全库只有一套滚动条——`.hk-scrollbar-track` /
//      `.hk-scrollbar-thumb`，DOM 由 Vue 侧的 useOverlayScrollbar.ts
//      （attachOverlayScrollbars）在运行时建出来；样式表
//      （packages/theme/styles/_scrollbar.scss）只管外观，已随 admin-hikari.css
//      进了页面。镜像没有移植这个 composable：hikari 自己的滚动区（弹窗正文、
//      下拉面板、抽屉）藏了原生条却什么都不画，宿主片段则露出原生条。
//   2. 窗口进出场。Modal / Drawer / Select 面板的过渡类
//      （`*-enter-from` / `-enter-active` / `-enter-to`、`*-leave-*`）样式全在，
//      驱动它的是 Vue 的 useSurfaceMachine（相位机）；镜像一个过渡类都不发，
//      关闭时节点当场移除，所以开关都是硬切。
//
// 这个文件把这两样按 hikari 自己的实现搬到 DOM 之外来驱动：不进 vdom、不碰
// wasm 的节点树，只读 DOM、往窗口的层元素上加 hikari 的类、往包装层末尾追加
// 滚动条的轨道。能这么做靠的是补丁器的一条不变量（tairitsu-web
// apply_patches）：子节点一律按实时 DOM 的下标定位，所以一个**始终排在父节点
// 末尾**的外来节点对 vdom 是不可见的——插入永远落在它前面，按下标的删除 /
// 更新也够不着它。滚动条的轨道和「正在退场的窗口」都停在这个位置上。
//
// 与 hikari 源码的对应（锁定 rev 25fd33c）：
//   attachOverlayScrollbars / promoteHost
//       ← packages/vue/src/composables/useOverlayScrollbar.ts + useHostPromotion.ts
//   runPhases / classesForPair（相位 → 类）
//       ← packages/vue/src/runtime/surfaceMachine.ts + composables/useSurfaceMachine.ts
//   REGIONS（滚动区登记表）
//       ← Vue 各组件里 attachOverlayScrollbars 的调用点（视口 / 宿主那两个参数）
//   SURFACES（窗口登记表）
//       ← Vue 各组件里 useSurfaceMachine 的 layers（层元素 + 过渡名前缀）
//
// 没有搬过来的两样（后台用不上）：滚动条旁的变更标记轨、折叠列表的非对称
// 滚动映射；窗口相位机里「开着的时候关 / 关着的时候开」的反转（vdom 每次开关
// 都换一个新节点，不存在同一个节点上的反转）。
//
// 这是宿主 chrome 的**源码**（TypeScript）：scripts/publish/build_tairitsu_admin.py
// 用 Node 的类型剥离把它编译成 plugin/wasm/admin-chrome.js（最终产物），
// admin-boot.js 在组件启动前装载（观察器要先于第一帧补丁就位）。剥离只删类型，
// 不改变语义——所以这里不能出现 enum / namespace 这类需要代码生成的 TypeScript。
(function () {
  'use strict';

  // ---------------------------------------------------------------------------
  // 宿主定位的提升（useHostPromotion.ts）
  // ---------------------------------------------------------------------------

  type AxisName = 'vertical' | 'horizontal' | 'both';

  /** `attachOverlayScrollbars` 的选项：轴，以及轨道的定位宿主。 */
  interface AttachOptions {
    axis?: AxisName;
    /** 必须恰好包着视口的那一层；缺省取视口的父节点。 */
    host?: Element | null;
  }

  /** 一个滚动视图上挂好的滚动条：`update` 重量尺寸，`detach` 摘干净。 */
  interface ScrollbarHandle {
    update(): void;
    detach(): void;
  }

  /** 一条轴（竖或横）自己的轨道、滑块与拖拽状态。 */
  interface AxisState {
    track: HTMLDivElement;
    thumb: HTMLDivElement;
    horizontal: boolean;
    dragging: boolean;
    dragStartClient: number;
    dragStartScroll: number;
    hideTimer: number;
  }

  interface AxisMetrics {
    scrollSize: number;
    clientSize: number;
    scrollPos: number;
  }

  interface DrawnScale {
    x: number;
    y: number;
  }

  /** 一条轴挂上的事件回调，卸下滚动条时按它逐个摘。 */
  interface AxisBinding {
    handlers: {onDown(event: MouseEvent): void; onMove(event: MouseEvent): void; onUp(): void};
    onTrackClick(event: MouseEvent): void;
    onEnter(): void;
    onLeave(): void;
  }

  /** `promoteHost` 的引用计数句柄：`release` 只撤销自己提的那一次。 */
  interface HostPromotion {
    promoted: boolean;
    release(): void;
  }

  // 轨道是 `position: absolute`，挂在宿主里；宿主若是 static，轨道会贴到更外层
  // 的定位祖先上去。首个调用者把它提成 `relative`，最后一个释放时还原——按
  // 引用计数，免得同一宿主上另一条滚动条的释放把定位抽走。
  const POSITION_GUARD_ATTR = 'data-hk-overlay-scrollbar-positioned';
  const promotedHosts = new WeakMap<Element, {count: number; saved: string}>();

  function promoteHost(host: HTMLElement): HostPromotion {
    let entry = promotedHosts.get(host);
    if (!entry) {
      entry = {count: 0, saved: host.style.position};
      promotedHosts.set(host, entry);
    }
    entry.count += 1;
    const computedPosition = getComputedStyle(host).position;
    const promoted = entry.count === 1 && (computedPosition === 'static' || computedPosition === '');
    if (promoted) host.style.position = 'relative';
    let released = false;
    return {
      promoted,
      release() {
        if (released) return;
        released = true;
        if (promotedHosts.get(host) !== entry) return;
        entry.count -= 1;
        if (entry.count <= 0) {
          // 只撤销自己加的那一次：调用方之后改过定位的，以调用方为准。
          if (host.style.position === 'relative') host.style.position = entry.saved;
          promotedHosts.delete(host);
        }
      },
    };
  }

  // ---------------------------------------------------------------------------
  // attachOverlayScrollbars（useOverlayScrollbar.ts）
  // ---------------------------------------------------------------------------

  function axisMetrics(viewport: HTMLElement, horizontal: boolean): AxisMetrics {
    return {
      scrollSize: horizontal ? viewport.scrollWidth : viewport.scrollHeight,
      clientSize: horizontal ? viewport.clientWidth : viewport.clientHeight,
      scrollPos: horizontal ? viewport.scrollLeft : viewport.scrollTop,
    };
  }

  function isRtlAxis(viewport: HTMLElement, horizontal: boolean): boolean {
    if (!horizontal) return false;
    return getComputedStyle(viewport).direction === 'rtl';
  }

  function makeAxisState(horizontal: boolean): AxisState {
    const track = document.createElement('div');
    track.className = 'hk-scrollbar-track';
    if (horizontal) track.setAttribute('data-axis', 'horizontal');
    const thumb = document.createElement('div');
    thumb.className = 'hk-scrollbar-thumb';
    track.appendChild(thumb);
    return {track, thumb, horizontal, dragging: false, dragStartClient: 0, dragStartScroll: 0, hideTimer: 0};
  }

  // 画出来的尺寸 ÷ 排版尺寸（layoutGeometry.ts 的 drawnScale）：指针走的是画
  // 出来的像素，轨道是排版出来的，根被缩放 / 缩放视图时两者不一样。
  function drawnScale(element: HTMLElement): DrawnScale {
    const rect = element.getBoundingClientRect();
    return {
      x: element.offsetWidth > 0 ? rect.width / element.offsetWidth : 0,
      y: element.offsetHeight > 0 ? rect.height / element.offsetHeight : 0,
    };
  }

  // 把共享的滚动条外观挂到一个滚动视口上。`opts.axis` 是 `"vertical"`（默认）、
  // `"horizontal"` 或 `"both"`；`opts.host` 是轨道的定位宿主——必须是**恰好包着
  // 视口**的那一层（轨道的内缩从它的边算起），默认取视口的父节点。
  function attachOverlayScrollbars(viewport: HTMLElement, opts?: AttachOptions): ScrollbarHandle {
    const options = opts || {};
    const axis: AxisName = options.axis || 'vertical';
    const parent = (options.host || viewport.parentElement) as HTMLElement | null;
    if (!parent) return {update() {}, detach() {}};

    const promotion = promoteHost(parent);
    if (promotion.promoted) parent.setAttribute(POSITION_GUARD_ATTR, 'true');

    const states: AxisState[] = [];
    if (axis !== 'horizontal') states.push(makeAxisState(false));
    if (axis !== 'vertical') states.push(makeAxisState(true));
    for (const state of states) parent.appendChild(state.track);

    let detached = false;
    let resizeObserver: ResizeObserver | null = null;

    function updateAxis(state: AxisState, horizontal: boolean): void {
      const metrics = axisMetrics(viewport, horizontal);
      if (metrics.scrollSize <= metrics.clientSize) {
        // 内容装得下：不画条。
        state.track.style.display = 'none';
        return;
      }
      state.track.style.display = '';
      const trackSize = horizontal ? state.track.clientWidth : state.track.clientHeight;
      const thumbSize = Math.max((metrics.clientSize / metrics.scrollSize) * trackSize, 20);
      const maxTrack = trackSize - thumbSize;
      // 从右往左的滚动条 scrollLeft 从 0 往负数走，进度取绝对值，滑块停在轨道
      // 右端、往左走，与从左往右的镜像。
      const rtl = isRtlAxis(viewport, horizontal);
      const maxScroll = metrics.scrollSize - metrics.clientSize;
      const progress = maxScroll > 0 ? Math.abs(metrics.scrollPos) / maxScroll : 0;
      const offset = (rtl ? 1 - progress : progress) * maxTrack;
      if (horizontal) {
        state.thumb.style.width = thumbSize + 'px';
        state.thumb.style.transform = 'translateX(' + offset + 'px)';
      } else {
        state.thumb.style.height = thumbSize + 'px';
        state.thumb.style.transform = 'translateY(' + offset + 'px)';
      }
    }

    function update(): void {
      if (detached) return;
      for (const state of states) updateAxis(state, state.horizontal);
    }

    // 滚动时亮一下，过一会儿自己淡掉。
    function flash(state: AxisState): void {
      state.track.classList.add('is-scrolling');
      clearTimeout(state.hideTimer);
      state.hideTimer = window.setTimeout(() => state.track.classList.remove('is-scrolling'), 1200);
    }

    function onScroll(): void {
      update();
      for (const state of states) flash(state);
    }

    function makeDragHandlers(
      state: AxisState,
      horizontal: boolean,
    ): {onDown(event: MouseEvent): void; onMove(event: MouseEvent): void; onUp(): void} {
      const onMove = (event: MouseEvent): void => {
        if (!state.dragging) return;
        const metrics = axisMetrics(viewport, horizontal);
        // 指针移动的是画出来的像素，要先换算成轨道自己的单位，滑块才跟手。
        const drawnDelta = (horizontal ? event.clientX : event.clientY) - state.dragStartClient;
        const space = drawnScale(state.track);
        const factor = horizontal ? space.x : space.y;
        const delta = factor > 0 ? drawnDelta / factor : drawnDelta;
        // 与 updateAxis 同一套算式：滑块按轨道的盒子量，拖动的行程除以同一个数。
        const trackSize = horizontal ? state.track.clientWidth : state.track.clientHeight;
        const measured = trackSize > 0 ? trackSize : metrics.clientSize;
        const thumbSize = Math.max((metrics.clientSize / metrics.scrollSize) * measured, 20);
        const trackRange = measured - thumbSize;
        if (trackRange <= 0) return;
        const target = state.dragStartScroll + (delta / trackRange) * (metrics.scrollSize - metrics.clientSize);
        if (horizontal) viewport.scrollLeft = target;
        else viewport.scrollTop = target;
      };
      const onUp = (): void => {
        state.dragging = false;
        state.thumb.classList.remove('is-dragging');
        document.removeEventListener('mousemove', onMove);
        document.removeEventListener('mouseup', onUp);
      };
      const onDown = (event: MouseEvent): void => {
        event.preventDefault();
        event.stopPropagation();
        state.dragging = true;
        state.dragStartClient = horizontal ? event.clientX : event.clientY;
        state.dragStartScroll = horizontal ? viewport.scrollLeft : viewport.scrollTop;
        state.thumb.classList.add('is-dragging');
        document.addEventListener('mousemove', onMove);
        document.addEventListener('mouseup', onUp);
      };
      return {onDown, onMove, onUp};
    }

    function attachAxis(state: AxisState): AxisBinding {
      const horizontal = state.horizontal;
      const handlers = makeDragHandlers(state, horizontal);
      const onTrackClick = (event: MouseEvent): void => {
        if (event.target === state.thumb) return;
        const rect = state.track.getBoundingClientRect();
        const ratio = horizontal
          ? (event.clientX - rect.left) / rect.width
          : (event.clientY - rect.top) / rect.height;
        const metrics = axisMetrics(viewport, horizontal);
        const max = metrics.scrollSize - metrics.clientSize;
        if (horizontal) {
          const rtl = isRtlAxis(viewport, true);
          viewport.scrollLeft = rtl ? (ratio - 1) * max : ratio * max;
        } else {
          viewport.scrollTop = ratio * max;
        }
      };
      const onEnter = (): void => state.track.classList.add('is-hovering');
      const onLeave = (): void => state.track.classList.remove('is-hovering');
      state.thumb.addEventListener('mousedown', handlers.onDown);
      state.track.addEventListener('click', onTrackClick);
      state.track.addEventListener('mouseenter', onEnter);
      state.track.addEventListener('mouseleave', onLeave);
      return {handlers, onTrackClick, onEnter, onLeave};
    }

    const axisBindings = states.map((state) => ({state, binding: attachAxis(state)}));

    viewport.addEventListener('scroll', onScroll, {passive: true});
    if (typeof ResizeObserver !== 'undefined') {
      resizeObserver = new ResizeObserver(update);
      resizeObserver.observe(viewport);
    }
    update();

    return {
      update,
      detach() {
        if (detached) return;
        detached = true;
        viewport.removeEventListener('scroll', onScroll);
        if (resizeObserver) resizeObserver.disconnect();
        resizeObserver = null;
        for (const {state, binding} of axisBindings) {
          state.thumb.removeEventListener('mousedown', binding.handlers.onDown);
          state.track.removeEventListener('click', binding.onTrackClick);
          state.track.removeEventListener('mouseenter', binding.onEnter);
          state.track.removeEventListener('mouseleave', binding.onLeave);
          document.removeEventListener('mousemove', binding.handlers.onMove);
          document.removeEventListener('mouseup', binding.handlers.onUp);
          clearTimeout(state.hideTimer);
          state.track.remove();
        }
        promotion.release();
        if (parent.style.position !== 'relative') parent.removeAttribute(POSITION_GUARD_ATTR);
      },
    };
  }

  // ---------------------------------------------------------------------------
  // 滚动区登记表：哪个元素滚、轨道挂在哪一层
  // ---------------------------------------------------------------------------

  /** 一条滚动区登记：视口选择器、可选的宿主选择器（null = 视口的父节点）、可选固定轴。 */
  interface Region {
    viewport: string;
    host: string | null;
    axis: AxisName | null;
  }

  // 与 Vue 各组件的调用点一一对应。宿主片段（后台自己的滚动区）统一写成
  // `data-hk-scroll`（宿主）包着 `data-hk-scroll-viewport`（视口）两层，登记
  // 表只收这一条约定；视口上的 `data-hk-scroll-axis` 选轴，默认竖向。
  const REGIONS: Region[] = [
    {viewport: '.s-admin-shell-scroll', host: '.s-admin-shell-main', axis: 'vertical'},
    {viewport: '.hk-modal-body-scroll', host: '.hk-modal-body', axis: 'vertical'},
    {viewport: '.hk-select-popout-body', host: '.hk-select-popout-host', axis: 'vertical'},
    {viewport: '.hk-select-popout:not(.is-pinned-header)', host: '.hk-select-popout-host', axis: 'vertical'},
    {viewport: '.hk-select-sheet-list', host: '.hk-select-sheet-body', axis: 'vertical'},
    {viewport: '.hk-drawer-body', host: '.hk-drawer-body-wrap', axis: 'vertical'},
    {viewport: '[data-hk-scroll-viewport]', host: null, axis: null},
  ];

  function regionAxis(region: Region, viewport: HTMLElement): AxisName {
    if (region.axis) return region.axis;
    const declared = viewport.getAttribute('data-hk-scroll-axis');
    return declared === 'horizontal' || declared === 'both' ? declared : 'vertical';
  }

  // 视口 → 滚动条句柄。视口从文档里摘掉后下一次扫描就释放，所以强引用不会积压。
  const attached = new Map<HTMLElement, ScrollbarHandle>();

  function scanRegions(): void {
    for (const region of REGIONS) {
      for (const viewport of document.querySelectorAll<HTMLElement>(region.viewport)) {
        if (attached.has(viewport)) continue;
        const host = (
          region.host ? viewport.closest<HTMLElement>(region.host) : viewport.parentElement
        ) as HTMLElement | null;
        // 宿主必须恰好包着视口：找不到就别乱挂。
        if (!host) continue;
        attached.set(viewport, attachOverlayScrollbars(viewport, {axis: regionAxis(region, viewport), host}));
      }
    }
    for (const [viewport, handle] of attached) {
      if (viewport.isConnected) continue;
      handle.detach();
      attached.delete(viewport);
    }
  }

  function updateScrollbars(): void {
    for (const handle of attached.values()) handle.update();
  }

  // ---------------------------------------------------------------------------
  // 进出场（surfaceMachine.ts + useSurfaceMachine.ts）
  // ---------------------------------------------------------------------------

  type PhasePair = 'enter-from' | 'enter-to' | 'leave-from' | 'leave-to';

  /** 窗口登记表里的一层：在根之内找哪个元素、挂哪个过渡名前缀。 */
  interface SurfaceLayer {
    select?: string;
    prefix: (el: HTMLElement) => string;
  }

  /** 一类窗口：vdom 插入 / 移除的根，可选的同进退兄弟节点，以及各层的过渡名。 */
  interface Surface {
    root: string;
    with?: string;
    /** `false` = 入场由后台自己的 keyframes 管，这里只补退场。 */
    enter?: boolean;
    /** `true` = 退场不因用户在别处上手而提前落幕（提示条）。 */
    linger?: boolean;
    layers: SurfaceLayer[];
  }

  /** 解出来的一层：具体元素 + 这一回合要用的过渡名前缀。 */
  interface ResolvedLayer {
    el: HTMLElement;
    prefix: string;
  }

  /** 一批变动里的一条节点记录：节点与它当时的父节点。 */
  interface MutationEntry {
    node: Element;
    parent: Node;
  }

  // `*From` 相位里等一会儿再翻到 `*To`（给起始姿势留出画过的一帧）；翻过去之后
  // 到截止还留的余量。与 useSurfaceMachine 的 flipBudget / slack 同值。
  const FLIP_BUDGET_MS = 120;
  const SLACK_MS = 80;
  // 退场中的窗口带的标记：vdom 已经撒手，节点只是留下来演完。
  const LEAVING_ATTR = 'data-hk-leaving';

  // 元素此刻过渡的时长（含延迟），取 `transition-duration` 列表里最长的一档；
  // 没有过渡（减动效）就是 0。
  function transitionMs(element: HTMLElement): number {
    const style = getComputedStyle(element);
    const durations = parseTimeList(style.transitionDuration);
    const delays = parseTimeList(style.transitionDelay);
    let longest = 0;
    for (let i = 0; i < durations.length; i += 1) {
      longest = Math.max(longest, durations[i] + (delays[i % delays.length] || 0));
    }
    return longest;
  }

  function parseTimeList(value: string): number[] {
    if (!value) return [0];
    return value.split(',').map((part) => {
      const text = part.trim();
      const scale = text.endsWith('ms') ? 1 : 1000;
      const ms = parseFloat(text) * scale;
      return Number.isFinite(ms) ? Math.max(ms, 0) : 0;
    });
  }

  // `classesForPair`：相位 → Vue 风格的过渡类。名字与各家 SCSS 里已经在动的
  // 那批一模一样，换的只是谁、什么时候去翻这些类。
  function classesForPair(prefix: string, pair: PhasePair): string[] {
    switch (pair) {
      case 'enter-from': return [prefix + '-enter-from', prefix + '-enter-active'];
      case 'enter-to': return [prefix + '-enter-to', prefix + '-enter-active'];
      case 'leave-from': return [prefix + '-leave-from', prefix + '-leave-active'];
      case 'leave-to': return [prefix + '-leave-to', prefix + '-leave-active'];
      default: return [];
    }
  }

  // 相位机的一个回合：`from` 相位（起始姿势）→ 隔两帧翻到 `to` 相位 → 过渡跑完
  // （或到截止）→ `done`。截止一律用 setTimeout 兜底：帧 starving 时跳过动画，
  // 不停在半路。
  function runPhases(layers: ResolvedLayer[], entering: boolean, done: () => void): void {
    const fromPair: PhasePair = entering ? 'enter-from' : 'leave-from';
    const toPair: PhasePair = entering ? 'enter-to' : 'leave-to';
    const added = new Map<HTMLElement, string[]>(); // 元素 → 这一回合加在上面的类
    const paintFrom = (): void => {
      for (const layer of layers) {
        const classes = classesForPair(layer.prefix, fromPair);
        layer.el.classList.add(...classes);
        added.set(layer.el, classes);
      }
    };
    const clear = (): void => {
      for (const [el, classes] of added) el.classList.remove(...classes);
    };

    if (entering) {
      // vdom 是按最终姿势把节点插进来的，这里才给它换成起始姿势。中间要是有人
      // 强制算过一次样式，浏览器会把它当成一次样式变化、从「完全可见」过渡到
      // 起始姿势——闪一下再淡回来。起始姿势这一帧先用内联的 `transition: none`
      // 把过渡按住，下一帧再还回去（还回去时数值没变，起不了过渡）。
      const guards = layers.map((layer) => {
        const saved = layer.el.style.transition;
        layer.el.style.transition = 'none';
        return saved;
      });
      paintFrom();
      requestAnimationFrame(() => {
        layers.forEach((layer, i) => {
          layer.el.style.transition = guards[i];
        });
        arm();
      });
    } else {
      paintFrom();
      requestAnimationFrame(arm);
    }

    function arm(): void {
      let duration = 0;
      for (const layer of layers) duration = Math.max(duration, transitionMs(layer.el));
      if (!duration) {
        // 减动效：样式表把过渡关了，直接落位。
        clear();
        done();
        return;
      }
      let finished = false;
      let timer = 0;
      const finish = (): void => {
        if (finished) return;
        finished = true;
        clearTimeout(timer);
        clear();
        done();
      };
      timer = window.setTimeout(finish, FLIP_BUDGET_MS + duration + SLACK_MS);
      requestAnimationFrame(() => {
        if (finished) return;
        for (const layer of layers) {
          layer.el.classList.remove(...classesForPair(layer.prefix, fromPair));
          const classes = classesForPair(layer.prefix, toPair);
          layer.el.classList.add(...classes);
          added.set(layer.el, classes);
        }
        clearTimeout(timer);
        timer = window.setTimeout(finish, duration + SLACK_MS);
      });
    }
  }

  // 窗口登记表。`root` 是 vdom 插入 / 移除的那个节点；`with` 是与它同进同退的
  // 兄弟节点（遮罩 + 面板）；`layers` 是各自带过渡名前缀的层——`select` 在根
  // 之内找层元素，留空表示层就是根自己。
  const SURFACES: Surface[] = [
    // Modal（含确认框）：遮罩与面板各自过渡，面板的居中在 translate 上、不参与。
    {
      root: '.hk-modal-root',
      layers: [
        {select: '.hk-modal-overlay', prefix: () => 'hk-modal-overlay'},
        {select: '.hk-modal-content', prefix: () => 'hk-modal-content'},
      ],
    },
    // Select / 菜单的桌面下拉：过渡类挂在定位宿主自己身上，出发点跟着 data-side。
    {root: '.hk-select-popout-host', layers: [{prefix: () => 'hk-select-popout'}]},
    // Select / 菜单的手机底部弹层：遮罩 + 面板两个兄弟节点。
    {
      root: '.hk-select-sheet-scrim',
      with: '.hk-select-sheet-panel',
      layers: [
        {select: '.hk-select-sheet-scrim', prefix: () => 'hk-select-sheet-scrim'},
        {select: '.hk-select-sheet-panel', prefix: () => 'hk-select-sheet'},
      ],
    },
    // Drawer（窄屏导航）：遮罩 + 面板；面板的过渡名跟着停靠边走。
    {
      root: '.hk-drawer-overlay',
      with: '.hk-drawer-panel',
      layers: [
        {select: '.hk-drawer-overlay', prefix: () => 'hk-drawer-overlay'},
        {select: '.hk-drawer-panel', prefix: drawerSidePrefix},
      ],
    },
    // 提示条：入场是后台自己的 keyframes（admin-toast-in），这里只补退场，用的
    // 是 hikari Toast 的 leave 类。它飘在角落，不挡路，退场不因用户在别处上手
    // 而提前落幕（`linger`）。
    {root: '.admin-toast', enter: false, linger: true, layers: [{prefix: () => 'hk-toast'}]},
  ];

  const ROOT_SELECTOR = SURFACES.map((surface) => surface.root).join(',');

  function drawerSidePrefix(panel: HTMLElement): string {
    const side = Array.from(panel.classList).find((name) => /^hk-drawer-(left|right|top|bottom)$/.test(name));
    return side || 'hk-drawer-left';
  }

  function resolveLayers(surface: Surface, nodes: Element[]): ResolvedLayer[] {
    const layers: ResolvedLayer[] = [];
    for (const layer of surface.layers) {
      for (const node of nodes) {
        if (!layer.select || node.matches(layer.select)) {
          layers.push({el: node as HTMLElement, prefix: layer.prefix(node as HTMLElement)});
        } else {
          const el = node.querySelector<HTMLElement>(layer.select);
          if (el) layers.push({el, prefix: layer.prefix(el)});
        }
      }
    }
    return layers;
  }

  // 窗口挂上来了（根节点连同它的兄弟节点）：从起始姿势进场。
  function playEnter(surface: Surface, nodes: Element[]): void {
    // 同一类窗口还在退场的，此刻让位、当场摘掉。vdom 每次开关都换新节点，
    // 「关了马上又开」在这里就是相位机的反转——台上只留一个；否则新旧两份
    // 并存到退场演完，按内容找元素（label 的 for、按 class 的定位器）会串。
    const leavingSelector = surface.with ? surface.root + ',' + surface.with : surface.root;
    for (const stale of document.querySelectorAll(leavingSelector)) {
      if (stale.hasAttribute(LEAVING_ATTR)) stale.remove();
    }
    if (surface.enter === false) return;
    runPhases(resolveLayers(surface, nodes), true, () => {});
  }

  // 退场的窗口只剩画面，里面的控件不再是可寻址的。关掉之后紧接着再开一个的
  // 话，新旧两份会并存到退场演完：按 id 找元素（label 的 for、聚焦）和验收脚本
  // 的 testid 定位器都认文档里的第一个，摘掉旧的那份的 `id` / `data-testid`，
  // 命中的就只会是新窗口。vdom 已经撒手，改这些属性不会和补丁打架。
  function detachIdentity(node: Element): void {
    const forget = (el: Element): void => {
      el.removeAttribute('id');
      el.removeAttribute('data-testid');
    };
    forget(node);
    for (const el of node.querySelectorAll('[id], [data-testid]')) forget(el);
  }

  // 窗口被 vdom 摘掉了：把它放回原来的父节点末尾（对 vdom 不可见的位置），
  // 冻住内容演完退场，再把节点真正删掉。原地停放，包含块与层叠都还是原来的：
  // 弹窗里的下拉、头部里的菜单都贴得回原处。
  function playLeave(surface: Surface, nodes: Element[], parent: Node): void {
    for (const node of nodes) {
      detachIdentity(node);
      node.setAttribute(LEAVING_ATTR, '');
      node.setAttribute('inert', '');
      node.setAttribute('aria-hidden', 'true');
      (node as HTMLElement).style.pointerEvents = 'none';
      // 压到同层的新窗口之下：关掉之后紧接着再开一个时，退场的那个别盖在上面。
      const zIndex = parseInt(getComputedStyle(node).zIndex, 10);
      if (!Number.isNaN(zIndex)) (node as HTMLElement).style.zIndex = String(zIndex - 1);
    }
    for (const node of nodes) parent.appendChild(node);
    runPhases(resolveLayers(surface, nodes), false, () => {
      for (const node of nodes) node.remove();
    });
  }

  // 把一批变动里的根节点和它的兄弟节点配成一组窗口。`pool` 是同一批里的节点
  // 条目（带各自的父节点），`consumed` 记下已经归进某一组的。
  function groupSurface(
    surface: Surface,
    entry: MutationEntry,
    pool: MutationEntry[],
    consumed: WeakSet<Element>,
  ): Element[] {
    const nodes: Element[] = [entry.node];
    consumed.add(entry.node);
    if (surface.with) {
      for (const other of pool) {
        if (consumed.has(other.node) || other.parent !== entry.parent) continue;
        if (!other.node.matches(surface.with)) continue;
        nodes.push(other.node);
        consumed.add(other.node);
      }
    }
    return nodes;
  }

  // 用户一上手，还在退场的窗口立刻落幕。退场中的窗口不拦指针，点击会穿过去；
  // 点穿一个看得见却已经死了的窗口，比当场撤掉更别扭，也没道理让界面为一段
  // 动画空等。`linger` 的（提示条）不在此列。
  function finishLeaving(): void {
    for (const surface of SURFACES) {
      if (surface.linger) continue;
      const selector = surface.with ? surface.root + ',' + surface.with : surface.root;
      for (const node of document.querySelectorAll(selector)) {
        if (node.hasAttribute(LEAVING_ATTR)) node.remove();
      }
    }
  }

  function onMutations(records: MutationRecord[]): void {
    const added: MutationEntry[] = [];
    const removed: MutationEntry[] = [];
    for (const record of records) {
      for (const node of record.addedNodes) {
        if (node.nodeType === 1 && !(node as Element).hasAttribute(LEAVING_ATTR)) {
          added.push({node: node as Element, parent: record.target});
        }
      }
      for (const node of record.removedNodes) {
        if (node.nodeType === 1 && !(node as Element).hasAttribute(LEAVING_ATTR)) {
          removed.push({node: node as Element, parent: record.target});
        }
      }
    }

    // 退场：vdom 摘掉的窗口根节点。父节点也在这批里被摘了（整页连同里面的
    // 窗口一起没了）的不演。
    const leaving = new WeakSet<Element>();
    const consumed = new WeakSet<Element>();
    for (const entry of removed) {
      if (consumed.has(entry.node)) continue;
      const surface = SURFACES.find((candidate) => entry.node.matches(candidate.root));
      if (!surface) continue;
      const nodes = groupSurface(surface, entry, removed, consumed);
      if (!entry.parent.isConnected) continue;
      for (const node of nodes) leaving.add(node);
      playLeave(surface, nodes, entry.parent);
    }

    // 进场：vdom 新插入的窗口根节点，连同同一批里插进来的兄弟节点。自己就是
    // 根的直接进场；不是根的，在它的子树里找（整棵子树一次插进来的情况）。
    for (const entry of added) {
      if (leaving.has(entry.node) || entry.node.hasAttribute(LEAVING_ATTR)) continue;
      const own = SURFACES.find((candidate) => entry.node.matches(candidate.root));
      if (own) {
        playEnter(own, groupSurface(own, entry, added, new WeakSet()));
        continue;
      }
      for (const root of entry.node.querySelectorAll(ROOT_SELECTOR)) {
        if (root.hasAttribute(LEAVING_ATTR)) continue;
        const surface = SURFACES.find((candidate) => root.matches(candidate.root));
        if (!surface) continue;
        playEnter(surface, [root]);
      }
    }
  }

  // ---------------------------------------------------------------------------
  // 装配
  // ---------------------------------------------------------------------------

  let frame = 0;

  // 任何一批 DOM 变动之后：重扫滚动区（新开的弹窗要挂条），再把挂着的滚动条
  // 全部校一遍（「加载更多」把表格撑高了滑块也要跟上）。合成到下一帧，一批
  // 变动只量一次排版。
  function scheduleScan(): void {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      scanRegions();
      updateScrollbars();
    });
  }

  function start(): void {
    const observer = new MutationObserver((records) => {
      onMutations(records);
      scheduleScan();
    });
    observer.observe(document.documentElement, {
      childList: true,
      subtree: true,
      characterData: true,
      attributes: true,
      attributeFilter: ['class', 'style', 'hidden'],
    });
    for (const type of ['pointerdown', 'keydown', 'focusin']) {
      document.addEventListener(type, finishLeaving, true);
    }
    document.addEventListener('wheel', finishLeaving, {capture: true, passive: true});
    scanRegions();
    updateScrollbars();
  }

  (globalThis as unknown as {__adminChrome: unknown}).__adminChrome = {
    attachOverlayScrollbars,
    playEnter,
    playLeave,
    scanRegions,
    start,
  };

  if (document.documentElement) start();
  else document.addEventListener('DOMContentLoaded', start, {once: true});
})();
