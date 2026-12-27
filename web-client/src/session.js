import { InputQueue } from './input-queue.js';
import { VideoStats } from './video-stats.js';
import {t, language} from './i18n.js';
import { Socket } from './socket.js';
import { ready, wire, rendezvous, SERVER_KEY, handshake, passwordProof, wipe } from './protocol.js';

// 1.5.5 is the first Web client acknowledging each VP9 packet separately.
const WEB_VERSION = '1.5.5';
const VP9 = { codec: 'vp09.00.10.08', optimizeForLatency: true };
const ORIGIN = 'wss://desk.funti.cc';
export class Session {
  constructor(canvas, onState) {
    this.stats = new VideoStats();
    this.inputs = new InputQueue(value => {
      if (!this.canInput()) return;
      try { this.socket.send(value); } catch { this.fail('connection_closed'); }
    });
    this.canvas = canvas; this.onState = onState; this.closed = false;
    this.sockets = []; this.keys = null; this.decoder = null; this.connected = false; this.firstFrame = false;
    this.keyboard = null; this.filesAllowed = null; this.screen = { x: 0, y: 0 }; this.pendingFrames = 0;
    this.packetSizes = [];
    this.lastDraw = -Infinity;
  }
  async start(id, password, recovery = null) {
    await ready;
    if (this.closed) return;
    if (!/^[0-9]{6,16}$/.test(id) || (password === null ? !recovery?.valid() : !password || password.length > 256)) throw new Error('invalid_credentials');
    if (typeof VideoDecoder === 'undefined' || typeof EncodedVideoChunk === 'undefined') throw new Error('unsupported_browser');
    const capability = await VideoDecoder.isConfigSupported({ codec: 'vp09.00.10.08' });
    if (!capability.supported || this.closed) throw new Error('unsupported_browser');
    this.decoder = new VideoDecoder({ output: (frame) => this.draw(frame), error: () => this.fail('video_error') });
    this.decoder.configure(VP9);
    this.onState(t('Соединяемся с компьютером…'));
    const signal = new Socket(ORIGIN + '/ws/rendezvous', rendezvous); this.sockets.push(signal);
    await signal.opened;
    signal.send({ punch_hole_request: { id, licence_key: SERVER_KEY, conn_type: 0, nat_type: 2, force_relay: true, version: WEB_VERSION } });
    const reply = await signal.next(); signal.close();
    const relay = reply.relay_response;
    if (!relay?.uuid || !relay.pk?.length || relay.refuse_reason) throw new Error('computer_unavailable');
    if (this.closed) return;
    const socket = new Socket(ORIGIN + '/ws/relay', rendezvous); this.socket = socket; this.sockets.push(socket);
    await socket.opened;
    socket.send({ request_relay: { id, uuid: relay.uuid, secure: true, licence_key: SERVER_KEY, conn_type: 0 } });
    socket.type = wire;
    const first = await socket.next();
    const exchange = handshake(relay.pk, first.signed_id?.id, id);
    socket.send({ public_key: exchange.public_key });
    this.id = id; this.peerKey = exchange.peerKey.slice();
    this.keys = [exchange.sendKey, exchange.receiveKey]; socket.secure(this.keys);
    const hash = await socket.next();
    if (!hash.hash?.salt || !hash.hash?.challenge) throw new Error('invalid_handshake');
    const proof = recovery ? await recovery.proof(id, exchange.peerKey, hash.hash.salt, hash.hash.challenge, password) : await passwordProof(password, hash.hash.salt, hash.hash.challenge);
    password = '';
    if (this.closed) { wipe(proof); return; }
    try {
      socket.send({ login_request: { username: id, my_id: recovery?.auth.clientId || 'web-' + crypto.randomUUID(), ...(recovery ? { session_id: recovery.auth.sessionId } : {}), my_name: 'FuntiDesk Web',
        password: proof, version: WEB_VERSION, my_platform: 'Web', video_ack_required: true,
        option: { image_quality: 3, show_remote_cursor: 2, disable_audio: 2, disable_clipboard: 2, enable_file_transfer: 1,
          disable_camera: 2, supported_decoding: { ability_vp9: 1, prefer: 1 }, custom_fps: 30 },
      } });
    } finally { wipe(proof); }
    this.onState(t('Проверяем пароль и разрешения на компьютере…'));
    while (!this.closed) {
      const message = await socket.next(120000);
      if (message.hash) throw new Error('authentication_failed');
      if (message.login_response?.error) throw new Error('authentication_failed');
      if (message.login_response?.peer_info) {
        recovery?.authorize();
        const info = message.login_response.peer_info;
        this.displays = info.displays || []; this.display = info.current_display || 0;
        this.screen = info.displays?.[info.current_display || 0] || { x: 0, y: 0 };
        if (this.keyboard === null) this.keyboard = true;
        if (this.filesAllowed === null) this.filesAllowed = true;
        this.connected = true;
        this.onState(t('Подключено. Нажмите на экран для управления.'), true);
      }
      if (message.cursor_position) this.onCursor?.(message.cursor_position);
      if (message.test_delay && !message.test_delay.from_client) {
        const delay = message.test_delay.last_delay;
        if (delay > 0) this.stats.rttMs = delay;
        socket.send({ test_delay: message.test_delay });
      }
      if (message.misc?.permission_info && (message.misc.permission_info.permission || 0) === 0) {
        this.keyboard = message.misc.permission_info.enabled === true;
        if (!this.keyboard) {
          this.inputs.reset();
          this.onState(t('Компьютер разрешил только просмотр.'), true);
        }
      }
      if (message.misc?.permission_info?.permission === 4) { this.filesAllowed = message.misc.permission_info.enabled === true; this.onFilePermission?.(); }
      if (message.misc?.close_reason) throw new Error('remote_closed');
      if (message.misc?.switch_display) this.switchScreen(message.misc.switch_display);
      if (message.video_frame && this.connected) this.video(message.video_frame);
    }
  }
  switchScreen(screen) {
    this.inputs.reset();
    this.screen = screen;
    this.decoder.reset();
    this.decoder.configure(VP9);
    this.pendingFrames = 0;
    // A reset cancels outstanding output callbacks. Return those packet
    // credits before accepting frames from the next display.
    for (let i = 0; i < this.packetSizes.length; i++) {
      this.socket.send({ misc: { video_received: true } });
    }
    this.packetSizes.length = 0;
    this.lastDraw = -Infinity;
  }
  video(video) {
    if (!video.vp9s?.frames?.length || video.vp9s.frames.length > 128) throw new Error('unsupported_video');
    if (this.decoder.decodeQueueSize > 60 || this.pendingFrames > 60) throw new Error('video_overflow');
    this.packetSizes.push(video.vp9s.frames.length);
    for (const frame of video.vp9s.frames) {
      if (!frame.data?.length || !Number.isSafeInteger(Number(frame.pts || 0))) throw new Error('invalid_video');
      this.pendingFrames++;
      this.stats.peakQueue = Math.max(this.stats.peakQueue, this.pendingFrames);
      this.stats.bytes += frame.data.length;
      this.decoder.decode(new EncodedVideoChunk({ type: frame.key ? 'key' : 'delta', timestamp: Number(frame.pts || 0) * 1000, data: frame.data }));
    }
  }
  draw(frame) {
    try {
      if (this.closed) return;
      const { displayWidth: w, displayHeight: h } = frame;
      if (w <= 0 || h <= 0 || w > 8192 || h > 8192 || w * h > 33554432) { this.fail('invalid_video'); return; }
      const now = performance.now();
      this.pendingFrames--;
      // Decode all references. While catching up, paint at most once per
      // 16 ms, always showing the final frame even when the screen goes idle.
      if (!this.pendingFrames || now - this.lastDraw >= 16) {
        if (this.canvas.width !== w || this.canvas.height !== h) {
          this.canvas.width = w;
          this.canvas.height = h;
          this.onScreen?.();
        }
        this.canvas.getContext('2d', { alpha: false }).drawImage(frame, 0, 0);
        this.lastDraw = now;
        this.stats.drawn(performance.now());
        if (!this.firstFrame) this.onFirstFrame?.();
        this.firstFrame = true;
      }
      // The host sends a VideoFrame packet, possibly with several VP9 chunks.
      if (--this.packetSizes[0] === 0) {
        this.packetSizes.shift();
        this.socket.send({ misc: { video_received: true } });
      }
    } catch { this.fail('video_error'); } finally { frame.close(); }
  }
  canInput() {
    return !this.closed && this.connected && this.firstFrame && this.keyboard;
  }
  input(value) {
    if (this.canInput()) this.inputs.push(value);
  }
  configure(misc) {
    if (!this.closed && this.connected && this.firstFrame) {
      try { this.socket.send({ misc }); } catch { this.fail('connection_closed'); }
    }
  }
  fail(code) { this.failure = code; this.close(); this.onState(errorText(code)); }
  close() {
    if (this.closed) return;
    this.inputs.reset();
    this.onStatsStop?.();
    this.closed = true; this.connected = false; this.filesAllowed = false; this.onFilePermission?.(); this.keyboard = false;
    for (const socket of this.sockets) socket.close();
    if (this.decoder && this.decoder.state !== 'closed') this.decoder.close();
    if (this.keys) for (const key of this.keys) wipe(key);
    this.canvas.getContext('2d').clearRect(0, 0, this.canvas.width, this.canvas.height);
  }
}
export function errorText(code) {
  return ({ recovery_missing: t('Данные для восстановления отсутствуют. Введите пароль компьютера ещё раз.'),
    recovery_storage_unavailable: t('Хранилище вкладки недоступно. Для восстановления разрешите хранение данных сайта в настройках браузера или введите пароль ещё раз.'),
    recovery_navigation_unavailable: t('Браузер не сообщил об обновлении страницы. Введите пароль компьютера ещё раз.'),
    recovery_page_restored: t('Браузер вернул закрытую страницу сеанса. Подключитесь к компьютеру ещё раз.'),
    recovery_expired: t('Время восстановления истекло. Введите пароль компьютера ещё раз.'),
    recovery_unavailable: t('Данные доступа изменились. Введите пароль компьютера ещё раз.'), unsupported_browser: t('Нужен браузер с поддержкой WebCodecs VP9. Обновите Safari или Chrome и повторите попытку.'),
    invalid_credentials: t('Введите ID и временный или постоянный пароль компьютера.'),
    computer_unavailable: t('Компьютер недоступен. Проверьте ID и запущен ли FuntiDesk.'),
    authentication_failed: t('Компьютер отклонил вход. Проверьте пароль и разрешения на компьютере.'),
    client_update_required: t('Для безопасного веб-подключения обновите FuntiDesk на компьютере.'),
    remote_closed: t('Компьютер завершил сеанс.'), invalid_identity: t('Не удалось проверить ключ компьютера. Подключение остановлено.'),
    invalid_handshake: t('Не удалось установить защищённое соединение.'),
  })[code] || t('Соединение завершено или недоступно. Для новой попытки введите пароль ещё раз.');
}
