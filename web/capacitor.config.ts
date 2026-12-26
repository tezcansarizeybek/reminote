import type { CapacitorConfig } from '@capacitor/cli';

// The phone app is this web app in a native shell. The id is the one the
// Flutter app used, so it installs over it and keeps its Firebase setup.
const config: CapacitorConfig = {
  appId: 'dev.reminote.life_os',
  appName: 'Reminote',
  webDir: 'dist',
  android: { allowMixedContent: false },
  plugins: {
    // Edge to edge: the page gets the status and navigation bar sizes as --safe-area-inset-*.
    SystemBars: { insetsHandling: 'css', initialViewportFitValueHint: 'cover' },
    FirebaseAuthentication: { skipNativeAuth: true, providers: ['google.com'] },
    LocalNotifications: { smallIcon: 'ic_stat_reminote', iconColor: '#2F6B4F' },
  },
};

export default config;
