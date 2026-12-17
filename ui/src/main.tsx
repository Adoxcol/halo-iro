import React from 'react';
import ReactDOM from 'react-dom/client';
import App from './App';
import './index.css';
import './studio.css';

interface BoundaryState {
  error: Error | null;
}

class ErrorBoundary extends React.Component<{ children: React.ReactNode }, BoundaryState> {
  state: BoundaryState = { error: null };

  static getDerivedStateFromError(error: Error): BoundaryState {
    return { error };
  }

  componentDidCatch(error: Error, info: React.ErrorInfo) {
    console.error('halo-iro UI error:', error, info);
  }

  render() {
    if (this.state.error) {
      return (
        <main className="min-h-screen w-full flex items-center justify-center p-6 app-bg">
          <section className="frosted-panel hi-prose-card rounded-2xl p-8 space-y-4">
            <h1 className="hi-title">Something interrupted halo-iro</h1>
            <p className="hi-note">
              The interface hit an unexpected rendering error and recovered to prevent a blank screen.
            </p>
            <pre className="text-xs font-mono p-3 rounded-lg border border-current/15 overflow-auto max-h-40">
              {this.state.error.message || String(this.state.error)}
            </pre>
            <div className="flex flex-wrap gap-3 pt-2">
              <button
                type="button"
                className="hi-action hi-primary"
                onClick={() => this.setState({ error: null })}
              >
                Retry interface
              </button>
              <button
                type="button"
                className="hi-action"
                onClick={() => {
                  try {
                    localStorage.removeItem('halo.canvasTabs');
                    localStorage.removeItem('halo.activeCanvasTab');
                    localStorage.removeItem('halo.home.collapsed');
                  } catch {}
                  window.location.reload();
                }}
              >
                Reset UI layout &amp; reload
              </button>
            </div>
          </section>
        </main>
      );
    }
    return this.props.children;
  }
}

// A native thumb covers viewport/content of the track. Positioning the
// pill by the same ratio within that thumb gives it the full track to travel.
document.addEventListener('scroll', ({ target }) => {
  const el = target === document ? document.documentElement : target;
  if (!(el instanceof HTMLElement)) return;
  const fraction = (offset: number, range: number) =>
    (range > 0 ? Math.max(0, Math.min(1, offset / range)) * 100 : 0) + '%';
  el.style.setProperty('--thumb-y', fraction(el.scrollTop, el.scrollHeight - el.clientHeight));
  el.style.setProperty('--thumb-x', fraction(el.scrollLeft, el.scrollWidth - el.clientWidth));
}, { capture: true, passive: true });

ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      <App />
    </ErrorBoundary>
  </React.StrictMode>
);
