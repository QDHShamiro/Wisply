import 'package:flutter/material.dart';

import '../api/client.dart';
import '../api/models.dart';
import '../theme.dart';

class NewTaskScreen extends StatefulWidget {
  const NewTaskScreen({
    super.key,
    required this.client,
    required this.onUnauthorized,
  });

  final WisplyClient client;
  final VoidCallback onUnauthorized;

  @override
  State<NewTaskScreen> createState() => _NewTaskScreenState();
}

class _NewTaskScreenState extends State<NewTaskScreen> {
  final _text = TextEditingController();
  List<Project> _projects = const [];
  String? _dir;
  String? _error;
  bool _loading = true;
  bool _sending = false;

  @override
  void initState() {
    super.initState();
    _text.addListener(() => setState(() {}));
    _load();
  }

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  void _fail(ApiException e) {
    if (e.unauthorized) {
      widget.onUnauthorized();
      return;
    }
    if (mounted) {
      setState(() {
        _error = e.status == 403 ? 'Projekt unbekannt' : e.message;
        _loading = false;
        _sending = false;
      });
    }
  }

  Future<void> _load() async {
    try {
      final list = await widget.client.projects();
      if (!mounted) return;
      setState(() {
        _projects = list;
        _dir = list.isEmpty ? null : list.first.dir;
        _loading = false;
      });
    } on ApiException catch (e) {
      _fail(e);
    }
  }

  Future<void> _send() async {
    final dir = _dir;
    final text = _text.text.trim();
    if (dir == null || text.isEmpty) return;
    setState(() {
      _sending = true;
      _error = null;
    });
    try {
      await widget.client.startTask(dir, text);
      if (mounted) Navigator.of(context).pop(true);
    } on ApiException catch (e) {
      _fail(e);
    }
  }

  @override
  Widget build(BuildContext context) {
    final ready = _dir != null && _text.text.trim().isNotEmpty && !_sending;
    return Scaffold(
      appBar: AppBar(title: const Text('Neue Aufgabe')),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : ListView(
              padding: const EdgeInsets.all(16),
              children: [
                DropdownButtonFormField<String>(
                  key: const Key('project'),
                  initialValue: _dir,
                  isExpanded: true,
                  decoration: const InputDecoration(labelText: 'Projekt'),
                  items: [
                    for (final p in _projects)
                      DropdownMenuItem(
                        value: p.dir,
                        child: Text(
                          p.recent ? '${p.name}  ·  zuletzt' : p.name,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                  ],
                  onChanged: (v) => setState(() => _dir = v),
                ),
                const SizedBox(height: 16),
                TextField(
                  key: const Key('task'),
                  controller: _text,
                  minLines: 4,
                  maxLines: 12,
                  maxLength: 4000,
                  decoration: const InputDecoration(
                    labelText: 'Was soll Claude machen?',
                    alignLabelWithHint: true,
                  ),
                ),
                if (_error != null)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 12),
                    child: Text(
                      _error!,
                      style: const TextStyle(color: Palette.error),
                    ),
                  ),
                if (_projects.isEmpty)
                  const Padding(
                    padding: EdgeInsets.only(bottom: 12),
                    child: Text(
                      'Keine Projekte gefunden',
                      style: TextStyle(color: Palette.muted),
                    ),
                  ),
                FilledButton.icon(
                  key: const Key('start'),
                  onPressed: ready ? _send : null,
                  icon: const Icon(Icons.play_arrow),
                  label: Text(_sending ? 'Startet …' : 'Starten'),
                ),
              ],
            ),
    );
  }
}
