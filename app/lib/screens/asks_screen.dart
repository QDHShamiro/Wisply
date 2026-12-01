import 'package:flutter/material.dart';

import '../api/client.dart';
import '../api/models.dart';
import '../theme.dart';

class AsksScreen extends StatefulWidget {
  const AsksScreen({
    super.key,
    required this.client,
    required this.onUnauthorized,
    this.ticks,
  });

  final WisplyClient client;
  final VoidCallback onUnauthorized;
  final ValueNotifier<int>? ticks;

  @override
  State<AsksScreen> createState() => _AsksScreenState();
}

class _AsksScreenState extends State<AsksScreen> {
  List<Ask> _asks = const [];
  String? _error;
  bool _loading = true;
  final _busy = <String>{};

  @override
  void initState() {
    super.initState();
    widget.ticks?.addListener(_load);
    _load();
  }

  @override
  void dispose() {
    widget.ticks?.removeListener(_load);
    super.dispose();
  }

  void _fail(ApiException e) {
    if (e.unauthorized) {
      widget.onUnauthorized();
      return;
    }
    if (mounted) {
      setState(() {
        _error = e.message;
        _loading = false;
      });
    }
  }

  Future<void> _load() async {
    try {
      final list = await widget.client.asks();
      if (mounted) {
        setState(() {
          _asks = list;
          _error = null;
          _loading = false;
        });
      }
    } on ApiException catch (e) {
      _fail(e);
    }
  }

  Future<void> _answer(Ask a, String choice) async {
    setState(() => _busy.add(a.id));
    try {
      await widget.client.answer(a.id, choice);
      if (mounted) setState(() => _asks = [..._asks]..remove(a));
    } on ApiException catch (e) {
      if (e.status == 404) {
        await _load();
      } else {
        _fail(e);
      }
    } finally {
      if (mounted) setState(() => _busy.remove(a.id));
    }
  }

  Widget _card(Ask a) {
    final choices = a.choices.isEmpty ? const ['ja', 'nein'] : a.choices;
    final busy = _busy.contains(a.id);
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(a.question, style: const TextStyle(fontSize: 15)),
            const SizedBox(height: 12),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                for (final (i, c) in choices.indexed)
                  i == 0
                      ? FilledButton(
                          key: Key('ask-${a.id}-$i'),
                          onPressed: busy ? null : () => _answer(a, c),
                          child: Text(c),
                        )
                      : OutlinedButton(
                          key: Key('ask-${a.id}-$i'),
                          onPressed: busy ? null : () => _answer(a, c),
                          child: Text(c),
                        ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Freigaben')),
      body: RefreshIndicator(
        onRefresh: _load,
        child: ListView(
          physics: const AlwaysScrollableScrollPhysics(),
          padding: const EdgeInsets.all(16),
          children: [
            if (_error != null)
              Text(_error!, style: const TextStyle(color: Palette.error)),
            if (_loading)
              const Padding(
                padding: EdgeInsets.only(top: 120),
                child: Center(child: CircularProgressIndicator()),
              )
            else if (_asks.isEmpty)
              const Padding(
                padding: EdgeInsets.only(top: 120),
                child: Center(
                  child: Text(
                    'Nichts zu entscheiden',
                    style: TextStyle(color: Palette.muted),
                  ),
                ),
              ),
            for (final a in _asks) ...[_card(a), const SizedBox(height: 10)],
          ],
        ),
      ),
    );
  }
}
