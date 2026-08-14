package orders.cluster;

import io.aeron.archive.Archive;
import io.aeron.archive.ArchiveThreadingMode;
import io.aeron.cluster.ClusteredMediaDriver;
import io.aeron.cluster.ConsensusModule;
import io.aeron.cluster.service.ClusteredServiceContainer;
import io.aeron.driver.MediaDriver;
import io.aeron.driver.ThreadingMode;
import org.agrona.concurrent.ShutdownSignalBarrier;

import java.io.File;

/**
 * Embedded single-JVM launcher for one Aeron Cluster node: media driver +
 * archive + consensus module, all in one process, plus our pass-through
 * {@link PassThroughClusteredService} in a second embedded container.
 *
 * <p>Reads its configuration from system properties set by {@code run-node.sh}:
 * {@code aeron.cluster.member.id}, {@code aeron.cluster.members},
 * {@code aeron.cluster.dir}, {@code aeron.archive.dir}, {@code aeron.dir}.
 *
 * <p>Modelled on Aeron's own cluster examples
 * (io.aeron.samples.cluster.ClusterNode-style embedded launch). Not
 * compiled in the sandbox that generated it — see the top-level README's
 * "what's verified vs. not" section. Run {@code mvn package} and fix any
 * compile errors against your pinned aeron-all version; the embedded
 * media-driver/archive/consensus-module/service-container wiring shape is
 * standard and shouldn't need structural changes, just possible
 * method-name drift between Aeron versions.
 */
public class NodeMain
{
    public static void main(final String[] args) throws Exception
    {
        final int nodeId = Integer.getInteger("aeron.cluster.member.id", 0);
        final String clusterMembers = System.getProperty("aeron.cluster.members");
        final String clusterDir = System.getProperty("aeron.cluster.dir");
        final String archiveDir = System.getProperty("aeron.archive.dir");
        final String aeronDir = System.getProperty("aeron.dir");
        final String serviceName = System.getProperty(
            "aeron.cluster.service.name", "orders.cluster.PassThroughClusteredService");

        new File(clusterDir).mkdirs();
        new File(archiveDir).mkdirs();

        final MediaDriver.Context mediaDriverCtx = new MediaDriver.Context()
            .aeronDirectoryName(aeronDir)
            .threadingMode(ThreadingMode.SHARED)
            .dirDeleteOnStart(true)
            .dirDeleteOnShutdown(true);

        final Archive.Context archiveCtx = new Archive.Context()
            .archiveDir(new File(archiveDir))
            .threadingMode(ArchiveThreadingMode.SHARED)
            .controlChannel("aeron:udp?endpoint=localhost:" + (8010 + nodeId * 10))
            .localControlChannel("aeron:ipc")
            .replicationChannel("aeron:udp?endpoint=localhost:" + (8011 + nodeId * 10))
            .recordingEventsEnabled(false);

        final ConsensusModule.Context consensusModuleCtx = new ConsensusModule.Context()
            .clusterMemberId(nodeId)
            .clusterMembers(clusterMembers)
            .clusterDir(new File(clusterDir))
            .ingressChannel("aeron:udp?term-length=64k")
            .logChannel("aeron:udp?term-length=64k|control-mode=manual")
            .replicationChannel("aeron:udp?endpoint=localhost:0");

        try (ClusteredMediaDriver clusteredMediaDriver = ClusteredMediaDriver.launch(
                 mediaDriverCtx, archiveCtx, consensusModuleCtx))
        {
            final ClusteredServiceContainer.Context serviceCtx = new ClusteredServiceContainer.Context()
                .aeronDirectoryName(aeronDir)
                .archiveContext(new io.aeron.archive.client.AeronArchive.Context()
                    .controlRequestChannel("aeron:ipc")
                    .controlResponseChannel("aeron:ipc"))
                .clusterDir(new File(clusterDir))
                .clusteredService(newServiceInstance(serviceName));

            try (ClusteredServiceContainer container = ClusteredServiceContainer.launch(serviceCtx))
            {
                System.out.println("[cluster-node] node " + nodeId + " up. Ctrl-C to stop.");
                new ShutdownSignalBarrier().await();
            }
        }
    }

    private static io.aeron.cluster.service.ClusteredService newServiceInstance(final String className) throws Exception
    {
        return (io.aeron.cluster.service.ClusteredService)
            Class.forName(className).getDeclaredConstructor().newInstance();
    }
}