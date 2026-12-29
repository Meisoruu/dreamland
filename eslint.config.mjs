import globals from 'globals';

export default [
  { ignores: ['build/**', 'dist/**', 'dist-web/**', 'release/**', 'tmp/**', '.tmp/**'] },
  {
    files: ['**/*.{js,cjs,mjs}'],
    rules: {
      'no-undef': 'error',
      'no-dupe-keys': 'error',
      'no-dupe-class-members': 'error',
      'no-const-assign': 'error',
      'no-unreachable': 'error',
      'no-func-assign': 'error',
      'no-duplicate-case': 'error',
      'no-async-promise-executor': 'error',
    },
  },
  {
    files: ['game/**/*.js', 'web/**/*.js', 'launcher/ui/*.js'],
    languageOptions: { globals: globals.browser },
  },
  {
    files: ['game/js/chunk-worker.js'],
    languageOptions: { globals: globals.worker },
  },
  {
    files: ['main.js', 'preload.js', 'launcher/*.js', '**/*.cjs'],
    languageOptions: { sourceType: 'commonjs', globals: globals.node },
  },
  {
    files: ['**/*.mjs'],
    languageOptions: { globals: globals.nodeBuiltin },
  },
  { files: ['preload.js'], languageOptions: { globals: { window: 'readonly' } } },
  { files: ['web/shim/*.js'], languageOptions: { globals: { Buffer: 'readonly' } } },
];
