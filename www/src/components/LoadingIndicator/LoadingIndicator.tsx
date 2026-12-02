import { ProgressActivity } from "@material-symbols-svg/react";
import "./LoadingIndicator.css";

export function LoadingIndicator({ enabled }: { enabled: boolean }) {
    return <ProgressActivity
        className={[
            'loading-indicator',
            enabled ? 'loading-indicator-enabled' : undefined,
        ].filter(Boolean).join(' ')}
        title="Loading..."
    />
}
