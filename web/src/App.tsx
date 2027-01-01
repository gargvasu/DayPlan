import { AuthGate } from './features/auth/AuthGate.tsx'
import { DeviceAuthPage } from './features/auth/DeviceAuthPage.tsx'
import { Shell } from './features/shell/Shell.tsx'

export default function App() {
  const isDeviceAuth = window.location.pathname === '/auth/device'
  return (
    <AuthGate>
      {isDeviceAuth ? <DeviceAuthPage appName="DayPlan" /> : <Shell />}
    </AuthGate>
  )
}
