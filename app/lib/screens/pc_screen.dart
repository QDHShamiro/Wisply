import 'dart:async';

import 'package:flutter/material.dart';

import '../api/client.dart';
import '../api/models.dart';
import '../api/pc_models.dart';
import '../services/guard.dart';
import '../theme.dart';
import 'pc_controls.dart';

class PcScreen extends StatefulWidget {
  const PcScreen({
    super.key,
    required this.client,
    required this.guard,
    required this.onUnauthorized,
  });

  final WisplyClient client;
  final Guard guard;
  final VoidCallback onUnauthorized;

  @override
  State<PcScreen> createState() => _PcScreenState();
}

class _PcScreenState extends State<PcScreen> {
  Shot? _shot;
  PcValues? _values;
  PcActions? _actions;
  String? _error;
  bool _live = false;
  bool _grabbing = false;
  Timer? _tick;
  Timer? _again;

  @override
  void initState() {
    super.initState();
    _loadShot();
    _loadValues();
    _call(widget.client.actions).then((a) {
      if (a != null && mounted) setState(() => _actions = a);
    });
    _tick = Timer.periodic(const Duration(seconds: 3), (_) => _loadValues());
  }

  @override
  void dispose() {
    _live = false;
    _tick?.cancel();
    _again?.cancel();
    super.dispose();
  }

  Future<T?> _call<T>(Future<T> Function() run) async {
    try {
      final v = await run();
      if (mounted && _error != null) setState(() => _error = null);
      return v;
    } on ApiException catch (e) {
      if (e.unauthorized) {
        widget.onUnauthorized();
      } else if (mounted) {
        setState(() => _error = e.message);
      }
      return null;
    }
  }

  Future<void> _loadValues() async {
    final v = await _call(widget.client.pcValues);
    if (v != null && mounted) setState(() => _values = v);
  }

  Future<void> _loadShot() async {
    if (_grabbing) return;
    _grabbing = true;
    final s = await _call(
      () => widget.client.screen(width: _live ? 960 : 1280),
    );
    _grabbing = false;
    if (!mounted) return;
    setState(() {
      if (s != null) _shot = s;
      if (s == null) _live = false;
    });
  }

  Future<void> _toggleLive() async {
    setState(() => _live = !_live);
    while (_live && mounted) {
      await _loadShot();
      await Future<void>.delayed(const Duration(milliseconds: 120));
    }
  }

  Future<void> _send(Map<String, Object> event) async {
    await _call(() => widget.client.input(event));
    if (_live || !mounted) return;
    _again?.cancel();
    _again = Timer(const Duration(milliseconds: 500), _loadShot);
  }

  void _input(Map<String, Object> event) {
    _send(event);
  }

  Future<void> _pointAt(Offset p, Size size, {bool right = false}) async {
    final x = (p.dx / size.width).clamp(0.0, 1.0);
    final y = (p.dy / size.height).clamp(0.0, 1.0);
    await _call(() => widget.client.input({'kind': 'move', 'x': x, 'y': y}));
    await _send({'kind': 'click', 'button': right ? 'right' : 'left'});
  }

  void _say(String text) {
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(text)));
  }

  Future<bool> _confirm(String label) async {
    final yes = await showDialog<bool>(
      context: context,
      builder: (c) => AlertDialog(
        title: Text('$label?'),
        content: const Text('Der PC macht das sofort.'),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(c, false),
            child: const Text('Abbrechen'),
          ),
          FilledButton(
            key: const Key('sure-yes'),
            onPressed: () => Navigator.pop(c, true),
            child: Text(label),
          ),
        ],
      ),
    );
    if (yes != true) return false;
    final ok = await widget.guard.allow('PC: $label');
    if (!ok && mounted) _say('Nicht bestätigt');
    return ok;
  }

  Future<void> _act(String name) async {
    final label = actionLabels[name]?.$1 ?? name.replaceFirst('open-', '');
    final risky = _actions?.risky.contains(name) ?? false;
    if (risky && !await _confirm(label)) return;
    var ok = false;
    await _call(() async {
      await widget.client.act(name, sure: risky);
      ok = true;
    });
    if (mounted && ok) _say('$label: gesendet');
  }

  Widget _screen() {
    final s = _shot;
    if (s == null) {
      return AspectRatio(
        aspectRatio: 16 / 9,
        child: Center(
          child: _error == null
              ? const CircularProgressIndicator()
              : Text(_error!, style: const TextStyle(color: Palette.error)),
        ),
      );
    }
    return AspectRatio(
      aspectRatio: s.width / s.height,
      child: LayoutBuilder(
        builder: (context, box) => GestureDetector(
          key: const Key('screen'),
          onTapUp: (d) => _pointAt(d.localPosition, box.biggest),
          onLongPressStart: (d) =>
              _pointAt(d.localPosition, box.biggest, right: true),
          child: Image.memory(
            s.bytes,
            fit: BoxFit.fill,
            gaplessPlayback: true,
            errorBuilder: (_, _, _) => const ColoredBox(color: Palette.card),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final actions = _actions;
    return Scaffold(
      appBar: AppBar(
        title: const Text('PC'),
        actions: [
          IconButton(
            key: const Key('live'),
            onPressed: _toggleLive,
            icon: Icon(_live ? Icons.videocam : Icons.videocam_outlined),
            tooltip: _live ? 'Live aus' : 'Live an',
          ),
          IconButton(
            onPressed: _loadShot,
            icon: const Icon(Icons.refresh),
            tooltip: 'Neues Bild',
          ),
        ],
      ),
      body: ListView(
        padding: const EdgeInsets.all(12),
        children: [
          ClipRRect(borderRadius: BorderRadius.circular(8), child: _screen()),
          const SizedBox(height: 12),
          ValuesView(values: _values),
          const SizedBox(height: 12),
          TouchPad(onInput: _input),
          const SizedBox(height: 12),
          KeyBoardRow(onInput: _input),
          const SizedBox(height: 16),
          if (actions != null) ActionGrid(actions: actions, onAct: _act),
        ],
      ),
    );
  }
}
