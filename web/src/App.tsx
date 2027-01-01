import { AuthGate } from './features/auth/AuthGate.tsx'
import { DeviceAuthPage } from './features/auth/DeviceAuthPage.tsx'
import { Shell } from './features/shell/Shell.tsx'

export default function App() {
  const path = window.location.pathname
  const content =
    path === '/auth/device' ? (
      <DeviceAuthPage appName="DayPlan" mode="device" />
    ) : path === '/auth/authorize' ? (
      <DeviceAuthPage appName="DayPlan" mode="pkce" />
    ) : path === '/auth/success' ? (
      <main className="mx-auto flex min-h-dvh w-full max-w-md flex-col justify-center gap-4 p-6 text-center">
        <h1 className="text-2xl font-bold">Authorization complete</h1>
        <p className="text-sm text-muted-foreground">
          You can close this tab and return to your application or terminal.
        </p>
        <a href="/" className="text-sm font-medium text-tint underline">
          Back to DayPlan
        </a>
      </main>
    ) : (
      <Shell />
    )
  return <AuthGate>{content}</AuthGate>
}
