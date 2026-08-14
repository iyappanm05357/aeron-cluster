package orders.cluster;

// NOTE: this was written against the ClusteredService interface shape from
// memory/docs, not compiled here (this sandbox has no Maven Central access
// to pull aeron-all, so `mvn compile` could not be run against it). The
// exact method signatures (esp. onStart's second parameter and
// onNewLeadershipTermEvent's TimeUnit import) drift slightly between Aeron
// releases -- run `mvn compile` on your machine against the aeron-all
// version pinned in pom.xml and let your IDE/compiler fix up any signature
// mismatches against @Override errors. The *design* (a no-op pass-through
// service; the ConsensusModule's Archive recording is the source of truth;
// matching happens out-of-process in Rust) is the part that matters and
// does not depend on getting every parameter name exactly right.

import io.aeron.Image;
import io.aeron.cluster.codecs.CloseReason;
import io.aeron.cluster.service.ClientSession;
import io.aeron.cluster.service.Cluster;
import io.aeron.cluster.service.ClusteredService;
import io.aeron.logbuffer.Header;
import org.agrona.DirectBuffer;
import org.agrona.concurrent.IdleStrategy;
import org.agrona.concurrent.SleepingMillisIdleStrategy;

import java.util.concurrent.TimeUnit;

/**
 * Deliberately does no order-matching. Its only job is to let the real
 * ConsensusModule (Raft-style leader election + log replication +
 * snapshots) durably sequence the opaque SBE-encoded {@code orders}
 * messages coming from the Rust {@code cluster-client}.
 *
 * <p>Every replica's ConsensusModule already writes every committed
 * ingress message to its local Aeron Archive recording in identical
 * order — that's what makes the log the source of truth. This service
 * does not need to interpret the payload at all for that guarantee to
 * hold.
 *
 * <p>The actual matching engine runs OUTSIDE the JVM: a separate Rust
 * process on each node tails that Archive recording (via
 * {@code rusteron-archive} replay, matching the existing deterministic
 * replay-harness pattern already used elsewhere) and replays the exact
 * same ordered byte sequence into {@code matching_engine::Engine},
 * producing byte-identical order books on every replica.
 */
public class PassThroughClusteredService implements ClusteredService
{
    private Cluster cluster;
    private final IdleStrategy idleStrategy = new SleepingMillisIdleStrategy(1);

    @Override
    public void onStart(final Cluster cluster, final Image snapshotImage)
    {
        this.cluster = cluster;
        System.out.println("[cluster-node] service started, role=" + cluster.role());
        if (snapshotImage != null)
        {
            System.out.println("[cluster-node] restoring from snapshot image");
        }
    }

    @Override
    public void onSessionOpen(final ClientSession session, final long timestamp)
    {
        System.out.println("[cluster-node] session open id=" + session.id());
    }

    @Override
    public void onSessionClose(final ClientSession session, final long timestamp, final CloseReason closeReason)
    {
        System.out.println("[cluster-node] session close id=" + session.id() + " reason=" + closeReason);
    }

    @Override
    public void onSessionMessage(
        final ClientSession session,
        final long timestamp,
        final DirectBuffer buffer,
        final int offset,
        final int length,
        final Header header)
    {
        // Intentionally opaque: the ConsensusModule has already durably
        // sequenced this message into the replicated log/Archive recording
        // by the time this callback fires. Nothing to do here — the Rust
        // matching engine picks it up by tailing the recording directly.
    }

    @Override
    public void onTimerEvent(final long correlationId, final long timestamp)
    {
    }

    @Override
    public void onNewLeadershipTermEvent(
        final long leadershipTermId,
        final long logPosition,
        final long timestamp,
        final long termBaseLogPosition,
        final int leaderMemberId,
        final int logSessionId,
        final TimeUnit timeUnit,
        final int appVersion)
    {
        System.out.println("[cluster-node] new leadership term=" + leadershipTermId + " leader=" + leaderMemberId);
    }

    @Override
    public void onTakeSnapshot(final io.aeron.ExclusivePublication snapshotPublication)
    {
        // No in-JVM state to snapshot — the matching engine's state lives
        // in the Rust process and is reconstructed by replaying the
        // Archive recording from the start (or from a Rust-side snapshot,
        // out of scope for this minimal pass-through service).
    }

    @Override
    public void onRoleChange(final Cluster.Role newRole)
    {
        System.out.println("[cluster-node] role change -> " + newRole);
    }

    @Override
    public void onTerminate(final Cluster cluster)
    {
        System.out.println("[cluster-node] terminating");
    }
}