import { AuthGate } from './features/auth/AuthGate.tsx'
import { Shell } from './features/shell/Shell.tsx'

export default function App() {
  return (
    <AuthGate>
      <Shell />
    </AuthGate>
  )
}
