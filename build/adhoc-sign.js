// electron-builder afterPack hook.
// Napkin is not signed with an Apple Developer ID. On macOS we give the app an
// ad-hoc signature instead, so Apple Silicon Macs can open it after the usual
// "Open Anyway" step (an unsigned app is reported as "damaged" instead).
'use strict';

const { execFileSync } = require('child_process');
const path = require('path');

exports.default = async function adhocSign(context) {
  if (context.electronPlatformName !== 'darwin') return;
  const app = path.join(context.appOutDir, `${context.packager.appInfo.productFilename}.app`);
  execFileSync('codesign', ['--force', '--deep', '--sign', '-', app], { stdio: 'inherit' });
};
