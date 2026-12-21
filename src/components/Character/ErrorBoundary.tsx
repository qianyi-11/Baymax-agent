import { Component, type ReactNode } from "react";

interface ErrorBoundaryProps {
  /** Shown in place of the children after a failure. */
  fallback: ReactNode;
  onError: (error: unknown) => void;
  children: ReactNode;
}

interface ErrorBoundaryState {
  failed: boolean;
}

/**
 * Stops a failure in the 3D scene (model load, WebGL start-up) from taking
 * down the whole pet window.
 */
export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = { failed: false };

  static getDerivedStateFromError(): ErrorBoundaryState {
    return { failed: true };
  }

  componentDidCatch(error: unknown): void {
    console.error("[pet] 3D scene failed", error);
    this.props.onError(error);
  }

  render(): ReactNode {
    return this.state.failed ? this.props.fallback : this.props.children;
  }
}
