import 'dart:async';

import 'package:flutter/material.dart';

import '../api/pc_models.dart';
import '../theme.dart';

typedef SendInput = void Function(Map<String, Object> event);

const actionLabels = <String, (String, IconData)>{
  'lock': ('Sperren', Icons.lock_outline),
  'screen-off': ('Bildschirm aus', Icons.desktop_access_disabled),
  'vol-down': ('Leiser', Icons.volume_down),
  'mute': ('Stumm', Icons.volume_off),
  'vol-up': ('Lauter', Icons.volume_up),
  'prev': ('Zurück', Icons.skip_previous),
  'play': ('Play/Pause', Icons.play_arrow),
  'next': ('Weiter', Icons.skip_next),
  'restart': ('Neu starten', Icons.restart_alt),
  'shutdown': ('Herunterfahren', Icons.power_settings_new),
};

const _keys = <(String, String)>[
  ('Enter', 'enter'),
  ('Esc', 'esc'),
  ('⌫', 'backspace'),
  ('Tab', 'tab'),
  ('Strg+C', 'ctrl+c'),
  ('Strg+V', 'ctrl+v'),
  ('Strg+Z', 'ctrl+z'),
  ('Alt+Tab', 'alt+tab'),
  ('Start', 'ctrl+esc'),
];

class ValuesView extends StatelessWidget {
  const ValuesView({super.key, required this.values});

  final PcValues? values;

  String _n(double? v) => v == null ? '–' : v.toStringAsFixed(0);

  @override
  Widget build(BuildContext context) {
    final v = values;
    if (v == null) return const SizedBox.shrink();
    final items = <String>[
      'CPU ${_n(v.cpu)} %',
      if (v.ramTotal != null) 'RAM ${v.ramUsed}/${v.ramTotal} GB',
      if (v.gpuName != null) 'GPU ${_n(v.gpuLoad)} % · ${_n(v.gpuTemp)} °C',
      for (final d in v.drives) '${d.mount} ${_n(d.freeGb)} GB frei',
    ];
    return Wrap(
      spacing: 8,
      runSpacing: 8,
      children: [for (final t in items) Chip(label: Text(t))],
    );
  }
}

class TouchPad extends StatefulWidget {
  const TouchPad({super.key, required this.onInput});

  final SendInput onInput;

  @override
  State<TouchPad> createState() => _TouchPadState();
}

class _TouchPadState extends State<TouchPad> {
  Offset _moved = Offset.zero;
  Timer? _flush;

  @override
  void dispose() {
    _flush?.cancel();
    super.dispose();
  }

  void _drag(DragUpdateDetails d) {
    _moved += d.delta * 2;
    _flush ??= Timer(const Duration(milliseconds: 60), () {
      _flush = null;
      final m = _moved;
      _moved = Offset.zero;
      if (m == Offset.zero) return;
      widget.onInput({'kind': 'nudge', 'dx': m.dx.round(), 'dy': m.dy.round()});
    });
  }

  @override
  Widget build(BuildContext context) {
    return GestureDetector(
      key: const Key('pad'),
      onPanUpdate: _drag,
      onTap: () => widget.onInput({'kind': 'click', 'button': 'left'}),
      onDoubleTap: () =>
          widget.onInput({'kind': 'click', 'button': 'left', 'count': 2}),
      onLongPress: () => widget.onInput({'kind': 'click', 'button': 'right'}),
      child: Container(
        height: 150,
        decoration: BoxDecoration(
          color: Palette.card,
          border: Border.all(color: Palette.border),
          borderRadius: BorderRadius.circular(12),
        ),
        alignment: Alignment.center,
        child: const Text(
          'Touchpad: wischen, tippen, lange drücken',
          style: TextStyle(color: Palette.muted),
        ),
      ),
    );
  }
}

class KeyBoardRow extends StatefulWidget {
  const KeyBoardRow({super.key, required this.onInput});

  final SendInput onInput;

  @override
  State<KeyBoardRow> createState() => _KeyBoardRowState();
}

class _KeyBoardRowState extends State<KeyBoardRow> {
  final _text = TextEditingController();

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  void _send() {
    final t = _text.text;
    if (t.isEmpty) return;
    widget.onInput({'kind': 'type', 'text': t});
    _text.clear();
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: TextField(
                key: const Key('type-text'),
                controller: _text,
                decoration: const InputDecoration(hintText: 'Text tippen'),
                onSubmitted: (_) => _send(),
              ),
            ),
            IconButton(
              key: const Key('send-text'),
              onPressed: _send,
              icon: const Icon(Icons.keyboard_return),
              tooltip: 'Senden',
            ),
          ],
        ),
        const SizedBox(height: 8),
        Wrap(
          spacing: 6,
          runSpacing: 6,
          children: [
            for (final (label, combo) in _keys)
              ActionChip(
                key: Key('key-$combo'),
                label: Text(label),
                onPressed: () =>
                    widget.onInput({'kind': 'key', 'combo': combo}),
              ),
            ActionChip(
              key: const Key('wheel-up'),
              avatar: const Icon(Icons.arrow_upward, size: 16),
              label: const Text('Scroll'),
              onPressed: () => widget.onInput({'kind': 'wheel', 'delta': 240}),
            ),
            ActionChip(
              key: const Key('wheel-down'),
              avatar: const Icon(Icons.arrow_downward, size: 16),
              label: const Text('Scroll'),
              onPressed: () => widget.onInput({'kind': 'wheel', 'delta': -240}),
            ),
          ],
        ),
      ],
    );
  }
}

class ActionGrid extends StatelessWidget {
  const ActionGrid({super.key, required this.actions, required this.onAct});

  final PcActions actions;
  final void Function(String name) onAct;

  @override
  Widget build(BuildContext context) {
    return Wrap(
      spacing: 8,
      runSpacing: 8,
      children: [
        for (final name in actions.actions)
          OutlinedButton.icon(
            key: Key('act-$name'),
            onPressed: () => onAct(name),
            icon: Icon(actionLabels[name]?.$2 ?? Icons.bolt),
            label: Text(actionLabels[name]?.$1 ?? name),
            style: actions.risky.contains(name)
                ? OutlinedButton.styleFrom(foregroundColor: Palette.error)
                : null,
          ),
        for (final app in actions.apps)
          FilledButton.tonalIcon(
            key: Key('app-$app'),
            onPressed: () => onAct('open-$app'),
            icon: const Icon(Icons.open_in_new),
            label: Text(app),
          ),
      ],
    );
  }
}
